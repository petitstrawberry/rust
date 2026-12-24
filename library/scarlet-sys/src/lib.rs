//! Unsafe Scarlet Native syscall bindings.
//!
//! This crate is the raw syscall layer for Scarlet userland. It is deliberately
//! small: syscall numbers and ABI types live in `scarlet-abi`, while safe
//! object wrappers live above this crate.

#![no_std]

pub use scarlet_abi::{
    ERRNO_EADDRINUSE, ERRNO_EADDRNOTAVAIL, ERRNO_EAGAIN, ERRNO_EBADF, ERRNO_ECONNABORTED,
    ERRNO_ECONNREFUSED, ERRNO_ECONNRESET, ERRNO_EINTR, ERRNO_EINVAL, ERRNO_EIO, ERRNO_EISCONN,
    ERRNO_EMSGSIZE, ERRNO_ENETUNREACH, ERRNO_ENOTCONN, ERRNO_EOPNOTSUPP, ERRNO_EPROTONOSUPPORT,
    ERRNO_ETIMEDOUT, FILE_PERMISSION_EXECUTE, FILE_PERMISSION_READ, FILE_PERMISSION_WRITE,
    FILE_TYPE_BLOCK_DEVICE, FILE_TYPE_CHAR_DEVICE, FILE_TYPE_DIRECTORY, FILE_TYPE_PIPE,
    FILE_TYPE_REGULAR, FILE_TYPE_SOCKET, FILE_TYPE_SYMLINK, FILE_TYPE_UNKNOWN, Pid,
    RawEnvironmentExec, RawEnvironmentHandleMapping, RawFileMetadata, RawHandle,
    SCTL_SOCKET_GET_NONBLOCK, SCTL_SOCKET_GET_READ_TIMEOUT_MS, SCTL_SOCKET_GET_WRITE_TIMEOUT_MS,
    SCTL_SOCKET_SET_NONBLOCK, SCTL_SOCKET_SET_READ_TIMEOUT_MS, SCTL_SOCKET_SET_WRITE_TIMEOUT_MS,
    SCTL_SOCKET_TAKE_ERROR, Syscall, Tid,
};

// Bootstrap checks every library crate for every target, including architectures
// Scarlet does not run on. There are no system calls to bind on those.
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "riscv32",
    target_arch = "riscv64",
    target_arch = "x86_64"
))]
mod syscall;

pub use scarlet_abi::{fs, native_scalar, tls};
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "riscv32",
    target_arch = "riscv64",
    target_arch = "x86_64"
))]
pub use syscall::*;
