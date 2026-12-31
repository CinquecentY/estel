//! The channel on Windows: a named pipe that only the current user can
//! own and open. Every call to the system the channel makes is in this
//! file; every handle and buffer the system gives is owned by a value that
//! frees it.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{
    ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX,
    SECURITY_IDENTIFICATION,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::{HSTRING, PWSTR};

/// Why a channel could not be reached or made.
#[derive(Debug)]
pub(super) enum Reach {
    /// Nobody holds it.
    Missing,
    /// Its every instance is taken, or it is there and cannot be made.
    Busy,
    /// It belongs to someone else, or the system does not say who this is.
    NotOurs,
}

pub(super) type Connection = File;

/// Memory the system handed over, freed with `LocalFree`.
struct Local(HLOCAL);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer came from a call that hands its memory to the
        // caller to free with `LocalFree`, and is freed only here, once.
        unsafe { LocalFree(Some(self.0)) };
    }
}

/// The user this program runs as: the process token's user, kept in a
/// buffer of its own (aligned for the pointers inside it).
struct User(Vec<u64>);

impl User {
    fn current() -> std::io::Result<Self> {
        let mut raw = HANDLE::default();
        // SAFETY: `GetCurrentProcess` returns a pseudo handle that needs no
        // closing; `raw` is a valid place for the token handle.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) }?;
        // SAFETY: the call succeeded, so `raw` is a token handle this
        // process owns and closes once, through `token`.
        let token = unsafe { OwnedHandle::from_raw_handle(raw.0) };
        let token = HANDLE(token.as_raw_handle());
        let mut needed = 0u32;
        // SAFETY: a size query: no buffer, and `needed` is a valid place.
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
        let size = needed as usize;
        if size < std::mem::size_of::<TOKEN_USER>() {
            return Err(std::io::Error::other("the token's user has no size"));
        }
        let mut buffer = vec![0u64; size.div_ceil(8)];
        // SAFETY: `buffer` holds at least `needed` bytes and lives across
        // the call; `needed` is a valid place.
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                needed,
                &mut needed,
            )
        }?;
        if needed as usize > buffer.len() * 8 {
            return Err(std::io::Error::other("the token's user did not fit"));
        }
        Ok(Self(buffer))
    }

    /// The user's SID; it points into this value and lives as long.
    fn sid(&self) -> PSID {
        // SAFETY: the buffer was filled by `GetTokenInformation(TokenUser)`,
        // checked to hold a whole `TOKEN_USER`, and is aligned for it.
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }

    /// The SID as text, as in `S-1-5-21-…`.
    fn text(&self) -> std::io::Result<String> {
        let mut text = PWSTR::null();
        // SAFETY: the SID is valid while `self` lives; `text` is a valid
        // place for the string the call allocates.
        unsafe { ConvertSidToStringSidW(self.sid(), &mut text) }?;
        let _free = Local(HLOCAL(text.0.cast()));
        // SAFETY: the call succeeded, so `text` is a NUL-terminated string
        // that lives until `_free` drops.
        unsafe { text.to_string() }.map_err(std::io::Error::other)
    }
}

/// Whether `owner` is `user`.
fn same_user(owner: PSID, user: &User) -> bool {
    // SAFETY: both SIDs are valid for the call: `owner` is owned by the
    // caller's buffer, `user.sid()` by `user`.
    unsafe { EqualSid(owner, user.sid()) }.is_ok()
}

/// The pipe's name for `key` and `user`.
fn pipe_name(key: &str, user: &User) -> std::io::Result<String> {
    Ok(format!(r"\\.\pipe\estel-instance-{}-{key}", user.text()?))
}

/// Opens the channel as a client, and nothing else does: at the
/// identification level only, so the pipe's owner can never act as this
/// user; then refuses a pipe that another user owns, and lets its program
/// come forward.
pub(super) fn connect(key: &str) -> Result<Connection, Reach> {
    let user = User::current().map_err(|_| Reach::NotOurs)?;
    let name = pipe_name(key, &user).map_err(|_| Reach::NotOurs)?;
    let pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(&name)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Reach::Missing,
            _ if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => Reach::Busy,
            _ => Reach::NotOurs,
        })?;
    if !owned_by(&pipe, &user) {
        return Err(Reach::NotOurs);
    }
    let mut pid = 0u32;
    let handle = HANDLE(pipe.as_raw_handle());
    // SAFETY: `handle` is the open pipe, `pid` a valid place.
    if unsafe { GetNamedPipeServerProcessId(handle, &mut pid) }.is_ok() {
        // SAFETY: plain call on a number; a refusal changes nothing.
        let _ = unsafe { AllowSetForegroundWindow(pid) };
    }
    Ok(pipe)
}

/// Whether `user` owns the pipe `file`.
fn owned_by(file: &File, user: &User) -> bool {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the handle is open while `file` lives; `owner` and
    // `descriptor` are valid places; the descriptor the call allocates
    // holds `owner` and is freed by `_free` after the comparison.
    let found = unsafe {
        GetSecurityInfo(
            HANDLE(file.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
    };
    if found != ERROR_SUCCESS || descriptor.is_invalid() {
        return false;
    }
    let _free = Local(HLOCAL(descriptor.0));
    !owner.is_invalid() && same_user(owner, user)
}

/// The access the pipe gives: owned by the user, who alone may use it;
/// the list protected, so nothing is inherited.
fn rights(user: &User) -> std::io::Result<String> {
    let sid = user.text()?;
    Ok(format!("O:{sid}D:P(A;;GA;;;{sid})"))
}

/// The listening side of the channel: always one instance waiting.
pub(super) struct Server {
    name: HSTRING,
    rights: Local,
    waiting: Option<OwnedHandle>,
}

// SAFETY: the server moves to the listener thread once and is used only
// there; the descriptor `rights` points to is read, never shared.
unsafe impl Send for Server {}

impl Server {
    /// Makes the channel; refused when the name is there already.
    pub(super) fn make(key: &str) -> Result<Self, Reach> {
        let user = User::current().map_err(|_| Reach::NotOurs)?;
        let name = pipe_name(key, &user).map_err(|_| Reach::NotOurs)?;
        let sddl = rights(&user).map_err(|_| Reach::NotOurs)?;
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` lives across the call; `descriptor` is a valid
        // place for the descriptor it allocates, freed by `Local`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|_| Reach::NotOurs)?;
        let mut server = Self {
            name: HSTRING::from(name),
            rights: Local(HLOCAL(descriptor.0)),
            waiting: None,
        };
        server.waiting = Some(server.instance(true).map_err(|_| Reach::Busy)?);
        Ok(server)
    }

    /// One more instance of the pipe, the first only when `first`.
    fn instance(&self, first: bool) -> std::io::Result<OwnedHandle> {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.rights.0.0,
            bInheritHandle: false.into(),
        };
        let mode = if first {
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            PIPE_ACCESS_DUPLEX | FILE_FLAGS_AND_ATTRIBUTES(0)
        };
        // SAFETY: the name and the descriptor live in `self` across the
        // call; `attributes` lives on the stack across it.
        let pipe = unsafe {
            CreateNamedPipeW(
                &self.name,
                mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                4096,
                0,
                Some(&attributes),
            )
        };
        if pipe.is_invalid() {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: a valid pipe handle this process now owns, closed once.
        Ok(unsafe { OwnedHandle::from_raw_handle(pipe.0) })
    }

    /// Waits for the next start. The next instance is made before this
    /// one is connected, so a start always finds one free. `None` when the
    /// start closed before it was taken; an error when no instance is left
    /// and none can be made, or the system refuses to connect one: then
    /// the channel cannot go on.
    pub(super) fn accept(&mut self) -> std::io::Result<Option<Connection>> {
        let pipe = match self.waiting.take() {
            Some(pipe) => pipe,
            None => self.instance(false)?,
        };
        self.waiting = self.instance(false).ok();
        // SAFETY: `pipe` is an open pipe instance owned here.
        let connected = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) };
        match connected {
            Err(error) if error.code() == ERROR_NO_DATA.to_hresult() => Ok(None),
            Err(error) if error.code() != ERROR_PIPE_CONNECTED.to_hresult() => {
                Err(std::io::Error::other(error))
            }
            _ => Ok(Some(File::from(pipe))),
        }
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
