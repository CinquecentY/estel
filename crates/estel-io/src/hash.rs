//! A small, fixed hash for telling texts apart in file names and for
//! noticing a recovery file that was cut off or changed: 64-bit FNV-1a.
//! It gives the same value in every build and on every system.

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// The 64-bit FNV-1a hash of `bytes`.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    })
}

/// The hash of `bytes` as 16 lowercase hex digits.
pub fn hex16(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a(bytes))
}

#[cfg(test)]
mod tests {
    use super::hex16;

    #[test]
    fn the_hash_gives_the_published_values() {
        assert_eq!(hex16(b""), "cbf29ce484222325");
        assert_eq!(hex16(b"a"), "af63dc4c8601ec8c");
        assert_eq!(hex16(b"foobar"), "85944171f73967e8");
    }
}
