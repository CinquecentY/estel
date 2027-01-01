use std::os::windows::io::AsRawHandle;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSidToSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION,
    GetAce, GetAclInformation, GetSecurityDescriptorControl, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
};
use windows::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
use windows::core::HSTRING;

use super::*;

/// A key no running program uses.
fn test_key(name: &str) -> String {
    format!(
        "test-{name}-{}-{:x}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
    )
}

/// What a pipe's handle says about who owns it and who may use it.
#[derive(Debug, PartialEq)]
struct Rights {
    owned_by_user: bool,
    protected: bool,
    /// Each entry: allowed, for the user, with all access.
    entries: Vec<(bool, bool, bool)>,
}

fn rights_of(handle: HANDLE, user: &User) -> Rights {
    let mut owner = PSID::default();
    let mut list: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: an open handle and valid places; the descriptor is freed below.
    let found = unsafe {
        GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut list),
            None,
            Some(&mut descriptor),
        )
    };
    assert_eq!(found, ERROR_SUCCESS);
    let _free = Local(HLOCAL(descriptor.0));
    let mut control = 0u16;
    let mut revision = 0u32;
    // SAFETY: the descriptor is valid until `_free` drops.
    unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) }.unwrap();
    let mut size = ACL_SIZE_INFORMATION::default();
    assert!(!list.is_null(), "the pipe has an access list");
    // SAFETY: `list` points into the descriptor; `size` is a valid place
    // of the size passed.
    unsafe {
        GetAclInformation(
            list,
            (&raw mut size).cast(),
            std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    }
    .unwrap();
    let entries = (0..size.AceCount)
        .map(|index| {
            let mut entry = std::ptr::null_mut();
            // SAFETY: `index` is below the list's count.
            unsafe { GetAce(list, index, &mut entry) }.unwrap();
            let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
            // SAFETY: an entry of the list; its header says its kind, and
            // the SID starts at `SidStart` of an allowed entry.
            unsafe {
                let allowed = (*entry).Header.AceType == 0;
                let sid = PSID((&raw mut (*entry).SidStart).cast());
                (
                    allowed,
                    allowed && same_user(sid, user),
                    (*entry).Mask == FILE_ALL_ACCESS.0,
                )
            }
        })
        .collect();
    Rights {
        owned_by_user: same_user(owner, user),
        protected: control & SE_DACL_PROTECTED.0 != 0,
        entries,
    }
}

#[test]
fn the_pipe_is_owned_by_and_open_to_the_current_user_only() {
    let user = User::current().unwrap();
    let key = test_key("rights");
    let server = Server::make(&key).unwrap();
    let waiting = server.waiting.as_ref().unwrap();
    assert_eq!(
        rights_of(HANDLE(waiting.as_raw_handle()), &user),
        Rights {
            owned_by_user: true,
            protected: true,
            entries: vec![(true, true, true)],
        }
    );
    // The client side sees the same owner.
    let client = connect(&key).unwrap();
    assert!(owned_by(&client, &user));
    // Nobody else makes the name while it is held.
    assert!(matches!(Server::make(&key), Err(Reach::Busy)));
    assert!(matches!(connect(&test_key("nobody")), Err(Reach::Missing)));
}

#[test]
fn the_owner_check_takes_only_this_user() {
    let user = User::current().unwrap();
    let mut cases = vec![(user.text().unwrap(), true)];
    // The system, everyone, the administrators.
    for other in ["S-1-5-18", "S-1-1-0", "S-1-5-32-544"] {
        cases.push((other.to_owned(), false));
    }
    for (text, same) in cases {
        let mut sid = PSID::default();
        // SAFETY: a string that lives across the call; `sid` is freed below.
        unsafe { ConvertStringSidToSidW(&HSTRING::from(text.as_str()), &mut sid) }.unwrap();
        let _free = Local(HLOCAL(sid.0));
        assert_eq!(same_user(sid, &user), same, "{text}");
    }
}
