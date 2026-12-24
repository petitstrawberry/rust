//! Native userspace TLS mapping shared by the CRT, Rust std and C ABI.
//!
//! This is a runtime layout, not ELF TLS. A matching CRT initializes it before
//! constructors or user code; a thread creator initializes it before clone.
//! The initial mapping lives until process exit, and spawned-thread mappings
//! are released by the existing native thread-exit cleanup protocol.

/// Identifies the namespace-based TLS layout with an allocation-free errno.
pub const NATIVE_TLS_MAGIC: u32 = 0x5343_5401;
pub const NATIVE_TLS_SLOT_COUNT: usize = 1024;
pub const NATIVE_TLS_CLEANUP_OFFSET: usize = NATIVE_TLS_SLOT_COUNT * size_of::<usize>();
pub const NATIVE_TLS_MAPPING_SIZE: usize = NATIVE_TLS_CLEANUP_OFFSET + 4096;

/// Header at the architectural thread pointer (TPIDR_EL0, tp or the FS base).
///
/// Fields are owned by this thread, including when accessed by another DSO.
/// Namespace nodes remain private to the matching Rust TLS implementation.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NativeTlsHeader {
    /// Address of this header. User code cannot read the FS base itself, so it
    /// loads this word from FS:0, where the x86-64 psABI wants it as well.
    #[cfg(target_arch = "x86_64")]
    pub self_pointer: usize,
    pub namespace_head: usize,
    pub magic: u32,
    pub errno: i32,
}

impl NativeTlsHeader {
    /// The initial header of a mapping at `address`.
    pub const fn at(address: usize) -> Self {
        #[cfg(not(target_arch = "x86_64"))]
        let _ = address;
        Self {
            #[cfg(target_arch = "x86_64")]
            self_pointer: address,
            namespace_head: 0,
            magic: NATIVE_TLS_MAGIC,
            errno: 0,
        }
    }
}

const NAMESPACE_HEAD_OFFSET: usize =
    if cfg!(target_arch = "x86_64") { size_of::<usize>() } else { 0 };

const _: () = {
    #[cfg(target_arch = "x86_64")]
    assert!(core::mem::offset_of!(NativeTlsHeader, self_pointer) == 0);
    assert!(core::mem::offset_of!(NativeTlsHeader, namespace_head) == NAMESPACE_HEAD_OFFSET);
    assert!(
        core::mem::offset_of!(NativeTlsHeader, magic) == NAMESPACE_HEAD_OFFSET + size_of::<usize>()
    );
    assert!(
        core::mem::offset_of!(NativeTlsHeader, errno)
            == NAMESPACE_HEAD_OFFSET + size_of::<usize>() + 4
    );
    assert!(size_of::<NativeTlsHeader>() <= NATIVE_TLS_CLEANUP_OFFSET);
};
