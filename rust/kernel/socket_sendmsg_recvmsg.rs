// SPDX-License-Identifier: GPL-2.0

//! Native socket send and receive message state.
//!
//! Rust owns generic send and receive callback ordering, kernel message
//! helpers, system-call entry selection, ancillary-data staging and release,
//! batched destination reuse, partial message results, timeout stopping, and
//! all rollback paths. C retains message and iterator layouts, user copies,
//! descriptor lookup, protocol callbacks, allocation, scheduling, and time
//! primitives.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_void},
    mem::{size_of, MaybeUninit},
    ptr,
};
use macros::export;

type CompatMmsghdr = bindings::compat_mmsghdr;
type File = bindings::file;
type IOvec = bindings::iovec;
type KernelTimespec = bindings::__kernel_timespec;
type Kvec = bindings::kvec;
type Mmsghdr = bindings::mmsghdr;
type Msghdr = bindings::msghdr;
type OldTimespec32 = bindings::old_timespec32;
type Sock = bindings::sock;
type Socket = bindings::socket;
type Storage = bindings::__kernel_sockaddr_storage;
type Timespec64 = bindings::timespec64;
type UserMsghdr = bindings::user_msghdr;
type CmsgBuffer = bindings::rust_socket_cmsg_buffer;
type CompatMsghdr = bindings::compat_msghdr;

const EBADF: c_int = -(bindings::EBADF as c_int);
const EFAULT: c_int = -(bindings::EFAULT as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ENOBUFS: c_int = -(bindings::ENOBUFS as c_int);
const ENOTSOCK: c_int = -(bindings::ENOTSOCK as c_int);

const ITER_DEST: c_uint = bindings::ITER_DEST;
const ITER_SOURCE: c_uint = bindings::ITER_SOURCE;
const MSG_BATCH: c_uint = bindings::MSG_BATCH;
const MSG_CMSG_CLOEXEC: c_uint = bindings::MSG_CMSG_CLOEXEC;
const MSG_CMSG_COMPAT: c_uint = bindings::MSG_CMSG_COMPAT;
const MSG_DONTWAIT: c_uint = bindings::MSG_DONTWAIT;
const MSG_EOR: c_uint = bindings::MSG_EOR;
const MSG_ERRQUEUE: c_uint = bindings::MSG_ERRQUEUE;
const MSG_INTERNAL_SENDMSG_FLAGS: c_uint = bindings::MSG_INTERNAL_SENDMSG_FLAGS;
const MSG_OOB: c_uint = bindings::MSG_OOB;
const MSG_WAITFORONE: c_uint = bindings::MSG_WAITFORONE;

const UIO_FASTIOV: usize = bindings::UIO_FASTIOV as usize;
const UIO_MAXIOV: c_uint = bindings::UIO_MAXIOV;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const INT_MAX: usize = c_int::MAX as usize;
const UINT_MAX: c_uint = c_uint::MAX;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    SockSendEntry = 0,
    SockSendAddress = 1,
    SockSendDispatch = 2,
    KernelSendInit = 3,
    SockRecvEntry = 4,
    SockRecvDispatch = 5,
    KernelRecvInit = 6,
    SendtoEntry = 7,
    SendtoImport = 8,
    SendtoFd = 9,
    SendtoSock = 10,
    SendtoAddress = 11,
    SendtoFlags = 12,
    SendtoDispatch = 13,
    RecvfromEntry = 14,
    RecvfromImport = 15,
    RecvfromFd = 16,
    RecvfromSock = 17,
    RecvfromFlags = 18,
    RecvfromDispatch = 19,
    RecvfromAddress = 20,
    SendmsgEntry = 21,
    SendmsgCompat = 22,
    SendmsgFd = 23,
    SendmsgSock = 24,
    SendmsgMsghdr = 25,
    SendmsgControlEntry = 26,
    SendmsgControlLimit = 27,
    SendmsgControlMerge = 28,
    SendmsgControlCompat = 29,
    SendmsgControlAlloc = 30,
    SendmsgControlCopy = 31,
    SendmsgControlPublish = 32,
    SendmsgInternalFlags = 33,
    SendmsgNonblock = 34,
    SendmsgDuplicate = 35,
    SendmsgNosec = 36,
    SendmsgSecurity = 37,
    SendmsgRecordAddress = 38,
    SendmsgCleanup = 39,
    SendmsgIovCleanup = 40,
    SendmsgSockEntry = 41,
    SendmmsgEntry = 42,
    SendmmsgCompat = 43,
    SendmmsgClamp = 44,
    SendmmsgFd = 45,
    SendmmsgSock = 46,
    SendmmsgBatch = 47,
    SendmmsgLast = 48,
    SendmmsgDispatch = 49,
    SendmmsgLengthStore = 50,
    SendmmsgUsedStore = 51,
    SendmmsgCondResched = 52,
    RecvmsgEntry = 53,
    RecvmsgCompat = 54,
    RecvmsgFd = 55,
    RecvmsgSock = 56,
    RecvmsgMsghdr = 57,
    RecvmsgState = 58,
    RecvmsgNonblock = 59,
    RecvmsgNosec = 60,
    RecvmsgSecurity = 61,
    RecvmsgAddress = 62,
    RecvmsgFlagsStore = 63,
    RecvmsgControlStore = 64,
    RecvmsgSockEntry = 65,
    RecvmmsgEntry = 66,
    RecvmmsgGetTimeout = 67,
    RecvmmsgDispatch = 68,
    RecvmmsgPutTimeout = 69,
    RecvmmsgFd = 70,
    RecvmmsgSock = 71,
    RecvmmsgInitialError = 72,
    RecvmmsgRecv = 73,
    RecvmmsgLengthStore = 74,
    RecvmmsgWaitforone = 75,
    RecvmmsgTimeout = 76,
    RecvmmsgOob = 77,
    RecvmmsgStoreError = 78,
    RecvmmsgCondResched = 79,
}

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::RecvmmsgCondResched as usize + 1;
#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
#[inline]
fn injected(stage: Stage) -> bool {
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST))]
#[inline]
fn injected(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if injected(stage) {
        EIO
    } else {
        0
    }
}

struct FileRef {
    file: *mut File,
    needs_fput: bool,
}

impl FileRef {
    fn acquire(fd: c_int) -> Result<Self, c_int> {
        let mut needs_fput = false;
        // SAFETY: The descriptor lookup creates the same borrow or reference
        // that the C entry would hold for the complete operation.
        let file = unsafe { bindings::rust_helper_socket_fdget(fd as c_uint, &mut needs_fput) };

        if file.is_null() {
            Err(EBADF)
        } else {
            Ok(Self { file, needs_fput })
        }
    }

    fn socket(&self) -> Result<*mut Socket, c_int> {
        // SAFETY: The file reference remains live until this guard is dropped.
        let socket = unsafe { bindings::rust_helper_socket_from_file(self.file) };

        if socket.is_null() {
            Err(ENOTSOCK)
        } else {
            Ok(socket)
        }
    }
}

impl Drop for FileRef {
    fn drop(&mut self) {
        // SAFETY: This guard owns the descriptor reference state returned by
        // rust_helper_socket_fdget().
        unsafe { bindings::rust_helper_socket_fdput(self.file, self.needs_fput) };
    }
}

#[repr(C)]
struct UsedAddress {
    name: Storage,
    name_len: c_uint,
}

struct SendControl {
    sk: *mut Sock,
    buffer: CmsgBuffer,
    pointer: *mut c_void,
    length: c_int,
    allocated: bool,
}

impl SendControl {
    fn new(sk: *mut Sock) -> Self {
        Self {
            sk,
            // SAFETY: The control buffer is only used as byte storage.
            buffer: unsafe { MaybeUninit::zeroed().assume_init() },
            pointer: ptr::null_mut(),
            length: 0,
            allocated: false,
        }
    }

    fn stack_pointer(&mut self) -> *mut c_void {
        ptr::addr_of_mut!(self.buffer).cast()
    }

    /// Prepares ancillary data for a message dispatch.
    ///
    /// # Safety
    ///
    /// `msg` must remain live and describe a readable user control extent for
    /// the complete dispatch.
    unsafe fn prepare(
        &mut self,
        msg: *mut Msghdr,
        flags: c_uint,
        allowed_msghdr_flags: c_uint,
    ) -> Result<c_uint, c_int> {
        // SAFETY: The caller retains a live message header.
        let controllen = unsafe { (*msg).msg_controllen };
        let error = reach(Stage::SendmsgControlEntry);
        if error != 0 {
            return Err(error);
        }
        // SAFETY: The same live header supplies its input flags.
        let flags = flags | (unsafe { (*msg).msg_flags } & allowed_msghdr_flags);
        if controllen == 0 {
            return Ok(flags);
        }

        let error = reach(Stage::SendmsgControlLimit);
        if error != 0 {
            return Err(error);
        }
        if controllen > INT_MAX {
            return Err(ENOBUFS);
        }

        let error = reach(Stage::SendmsgControlMerge);
        if error != 0 {
            return Err(error);
        }
        self.length = controllen as c_int;
        let stack = self.stack_pointer();

        let error = reach(Stage::SendmsgControlCompat);
        if error != 0 {
            return Err(error);
        }
        if flags & MSG_CMSG_COMPAT != 0 {
            // SAFETY: The live socket and message supply the compat control
            // conversion. The helper owns any conversion allocation.
            let error = unsafe {
                bindings::cmsghdr_from_user_compat_to_kern(
                    msg,
                    self.sk,
                    stack.cast(),
                    size_of::<CmsgBuffer>() as c_int,
                )
            };
            if error != 0 {
                return Err(error);
            }
            // SAFETY: The conversion publishes either the stack buffer or an
            // allocation in the message.
            self.pointer = unsafe { (*msg).__bindgen_anon_1.msg_control };
            // SAFETY: The conversion published the matching control length in
            // the same live message.
            self.length = unsafe { (*msg).msg_controllen as c_int };
            self.allocated = self.pointer != stack;
            return Ok(flags);
        }

        let error = reach(Stage::SendmsgControlAlloc);
        if error != 0 {
            return Err(error);
        }
        if self.length as usize > size_of::<CmsgBuffer>() {
            // SAFETY: The live socket owns the memory accounting for this
            // temporary control allocation.
            self.pointer =
                unsafe { bindings::sock_kmalloc(self.sk, self.length, bindings::GFP_KERNEL) };
            if self.pointer.is_null() {
                return Err(ENOBUFS);
            }
            self.allocated = true;
        } else {
            self.pointer = stack;
        }

        let error = reach(Stage::SendmsgControlCopy);
        if error != 0 {
            return Err(error);
        }
        // SAFETY: The user pointer and length came from the copied message
        // header. The destination has room for the complete control extent.
        let copied = unsafe {
            bindings::rust_helper_socket_copy_from_user(
                self.pointer,
                (*msg).__bindgen_anon_1.msg_control_user,
                self.length as usize,
            )
        };
        if copied != 0 {
            return Err(EFAULT);
        }

        let error = reach(Stage::SendmsgControlPublish);
        if error != 0 {
            return Err(error);
        }
        // SAFETY: The destination is private storage owned by this state.
        unsafe {
            (*msg).__bindgen_anon_1.msg_control = self.pointer;
            (*msg).set_msg_control_is_user(false);
        }
        Ok(flags)
    }
}

impl Drop for SendControl {
    fn drop(&mut self) {
        let _ = reach(Stage::SendmsgCleanup);
        if self.allocated {
            // SAFETY: This state allocated the complete control extent and
            // remains the sole owner after message dispatch.
            unsafe { bindings::sock_kfree_s(self.sk, self.pointer, self.length) };
        }
    }
}

/// Returns the remaining message payload length.
///
/// # Safety
///
/// `msg` must remain live for the complete call.
#[inline]
unsafe fn msg_data_left(msg: *const Msghdr) -> usize {
    // SAFETY: The caller supplies a live message header.
    unsafe { bindings::rust_helper_socket_msg_data_left(msg) }
}

/// Returns whether the socket file has the nonblocking flag.
///
/// # Safety
///
/// `socket` must remain live and retain its associated file.
#[inline]
unsafe fn socket_nonblock(socket: *mut Socket) -> bool {
    // SAFETY: The live socket retains its associated file.
    unsafe { bindings::rust_helper_socket_file_nonblock((*socket).file) }
}

/// Imports a user message header into kernel message storage.
///
/// # Safety
///
/// `msg`, `user_msg`, `save_addr`, and `iov` must remain live for the complete
/// import. The caller must select an output buffer large enough for the copied
/// address.
unsafe fn copy_msghdr_from_user(
    msg: *mut Msghdr,
    user_msg: *mut UserMsghdr,
    save_addr: *mut *mut bindings::sockaddr,
    iov: *mut *mut IOvec,
    compat: bool,
    destination: bool,
) -> c_int {
    if compat {
        // SAFETY: The compat caller supplied a compat message header. The
        // layout conversion, address selection, and iovec import remain C
        // user-copy primitives.
        return unsafe {
            bindings::get_compat_msghdr(msg, user_msg.cast::<CompatMsghdr>(), save_addr, iov)
        };
    }

    let mut copied = MaybeUninit::<UserMsghdr>::uninit();
    // SAFETY: The user message extent is copied before use.
    let failed = unsafe {
        bindings::rust_helper_socket_copy_from_user(
            copied.as_mut_ptr().cast(),
            user_msg.cast(),
            size_of::<UserMsghdr>(),
        )
    };
    if failed != 0 {
        return EFAULT;
    }

    // SAFETY: The complete message header is now initialized.
    let user_msg = unsafe { copied.assume_init_mut() };
    // SAFETY: The destination message is live and the copied header supplies
    // the kernel name storage selected by the caller.
    let error = unsafe { bindings::__copy_msghdr(msg, user_msg, save_addr) };
    if error != 0 {
        return error;
    }

    // SAFETY: The copied iovec descriptor remains live through import, and
    // the iterator belongs to the caller's message header.
    let imported = unsafe {
        bindings::import_iovec(
            if destination {
                ITER_DEST as c_int
            } else {
                ITER_SOURCE as c_int
            },
            user_msg.msg_iov,
            user_msg.msg_iovlen as c_uint,
            UIO_FASTIOV as c_uint,
            iov,
            &mut (*msg).msg_iter,
        )
    };
    if imported < 0 {
        imported as c_int
    } else {
        0
    }
}

/// Dispatches a protocol send after the security hook.
///
/// # Safety
///
/// `sock` and `msg` must remain live for the complete callback.
#[export]
unsafe extern "C" fn sock_sendmsg_nosec(sock: *mut Socket, msg: *mut Msghdr) -> c_int {
    let error = reach(Stage::SockSendDispatch);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket and message are forwarded to the protocol.
    unsafe { bindings::rust_helper_socket_sendmsg_dispatch(sock, msg) }
}

/// Dispatches a message through the send security hook.
///
/// # Safety
///
/// `sock` and `msg` must remain live for the complete operation.
#[export]
unsafe extern "C" fn __sock_sendmsg(sock: *mut Socket, msg: *mut Msghdr) -> c_int {
    let error = reach(Stage::SendmsgSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The live message supplies the complete source length.
    let length = unsafe { msg_data_left(msg) };
    // SAFETY: The live socket is passed to the security hook.
    let error = unsafe { bindings::security_socket_sendmsg(sock, msg, length as c_int) };
    if error != 0 {
        return error;
    }
    // SAFETY: The same live socket and message now reach the protocol.
    unsafe { sock_sendmsg_nosec(sock, msg) }
}

/// Sends a kernel message through a socket.
///
/// # Safety
///
/// `sock` and `msg` must remain live for the complete operation.
#[export]
unsafe extern "C" fn sock_sendmsg(sock: *mut Socket, msg: *mut Msghdr) -> c_int {
    let error = reach(Stage::SockSendEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The message header is live and supplies both fields.
    let (save_addr, save_len) = unsafe { ((*msg).msg_name, (*msg).msg_namelen) };
    let mut address = MaybeUninit::<Storage>::uninit();

    if !save_addr.is_null() {
        let error = reach(Stage::SockSendAddress);
        if error != 0 {
            return error;
        }
        // SAFETY: The source address and destination storage cover the saved
        // nonnegative message address length.
        unsafe {
            bindings::rust_helper_socket_copy_address(
                address.as_mut_ptr().cast(),
                save_addr,
                save_len as c_uint,
            );
            (*msg).msg_name = address.as_mut_ptr().cast();
        }
    }

    // SAFETY: The message header remains live through dispatch.
    let result = unsafe { __sock_sendmsg(sock, msg) };
    // SAFETY: Restore the caller-owned address fields.
    unsafe {
        (*msg).msg_name = save_addr;
        (*msg).msg_namelen = save_len;
    }
    result
}

/// Sends a kernel vector through a socket.
///
/// # Safety
///
/// `sock`, `msg`, and `vec` must remain live for the complete operation.
#[export]
unsafe extern "C" fn kernel_sendmsg(
    sock: *mut Socket,
    msg: *mut Msghdr,
    vec: *mut Kvec,
    num: usize,
    size: usize,
) -> c_int {
    let error = reach(Stage::KernelSendInit);
    if error != 0 {
        return error;
    }
    // SAFETY: The vector and message storage are owned by the caller.
    unsafe { bindings::iov_iter_kvec(&mut (*msg).msg_iter, ITER_SOURCE, vec, num, size) };
    // SAFETY: The initialized message remains live for dispatch.
    unsafe { sock_sendmsg(sock, msg) }
}

/// Dispatches a protocol receive after the security hook.
///
/// # Safety
///
/// `sock` and `msg` must remain live for the complete callback.
#[export]
unsafe extern "C" fn sock_recvmsg_nosec(
    sock: *mut Socket,
    msg: *mut Msghdr,
    flags: c_int,
) -> c_int {
    let error = reach(Stage::SockRecvDispatch);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket and message are forwarded to the protocol.
    unsafe { bindings::rust_helper_socket_recvmsg_dispatch(sock, msg, flags) }
}

/// Receives a message through a socket.
///
/// # Safety
///
/// `sock` and `msg` must remain live for the complete operation.
#[export]
unsafe extern "C" fn sock_recvmsg(sock: *mut Socket, msg: *mut Msghdr, flags: c_int) -> c_int {
    let error = reach(Stage::SockRecvEntry);
    if error != 0 {
        return error;
    }
    // SAFETY: The live message supplies the requested destination length.
    let length = unsafe { msg_data_left(msg) };
    // SAFETY: The live socket is passed to the security hook.
    let error = unsafe { bindings::security_socket_recvmsg(sock, msg, length as c_int, flags) };
    if error != 0 {
        return error;
    }
    // SAFETY: The same live socket and message now reach the protocol.
    unsafe { sock_recvmsg_nosec(sock, msg, flags) }
}

/// Receives a kernel vector through a socket.
///
/// # Safety
///
/// `sock`, `msg`, and `vec` must remain live for the complete operation.
#[export]
unsafe extern "C" fn kernel_recvmsg(
    sock: *mut Socket,
    msg: *mut Msghdr,
    vec: *mut Kvec,
    num: usize,
    size: usize,
    flags: c_int,
) -> c_int {
    let error = reach(Stage::KernelRecvInit);
    if error != 0 {
        return error;
    }
    // SAFETY: The vector and message storage are owned by the caller.
    unsafe {
        (*msg).set_msg_control_is_user(false);
        bindings::iov_iter_kvec(&mut (*msg).msg_iter, ITER_DEST, vec, num, size);
    }
    // SAFETY: The initialized message remains live for dispatch.
    unsafe { sock_recvmsg(sock, msg, flags) }
}

/// Sends a user buffer to a socket address.
///
/// # Safety
///
/// The caller supplies descriptor and user-pointer extents valid for the
/// complete system-call operation.
#[export]
unsafe extern "C" fn __sys_sendto(
    fd: c_int,
    buff: *mut c_void,
    len: usize,
    flags: c_uint,
    address: *mut bindings::sockaddr,
    address_len: c_int,
) -> c_int {
    let error = reach(Stage::SendtoEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The zeroed message is initialized before any protocol callback.
    let mut msg = unsafe { MaybeUninit::<Msghdr>::zeroed().assume_init() };
    let error = reach(Stage::SendtoImport);
    if error != 0 {
        return error;
    }
    // SAFETY: The user extent is checked before it is retained.
    let error =
        unsafe { bindings::import_ubuf(ITER_SOURCE as c_int, buff, len, &mut msg.msg_iter) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::SendtoFd);
    if error != 0 {
        return error;
    }
    let file = match FileRef::acquire(fd) {
        Ok(file) => file,
        Err(error) => return error,
    };
    let error = reach(Stage::SendtoSock);
    if error != 0 {
        return error;
    }
    let socket = match file.socket() {
        Ok(socket) => socket,
        Err(error) => return error,
    };

    let mut storage = MaybeUninit::<Storage>::uninit();
    if !address.is_null() {
        let error = reach(Stage::SendtoAddress);
        if error != 0 {
            return error;
        }
        // SAFETY: The user address extent is copied into the local storage.
        let error = unsafe {
            bindings::move_addr_to_kernel(address.cast(), address_len, storage.as_mut_ptr())
        };
        if error < 0 {
            return error;
        }
        msg.msg_name = storage.as_mut_ptr().cast();
        msg.msg_namelen = address_len;
    }

    let error = reach(Stage::SendtoFlags);
    if error != 0 {
        return error;
    }
    let flags = flags & !MSG_INTERNAL_SENDMSG_FLAGS;
    // SAFETY: The file reference remains live under the descriptor guard.
    if unsafe { bindings::rust_helper_socket_file_nonblock(file.file) } {
        msg.msg_flags = flags | MSG_DONTWAIT;
    } else {
        msg.msg_flags = flags;
    }

    let error = reach(Stage::SendtoDispatch);
    if error != 0 {
        return error;
    }
    // SAFETY: The complete message is initialized and the socket is live.
    unsafe { __sock_sendmsg(socket, &mut msg) }
}

/// Receives a user buffer and sender address from a socket.
///
/// # Safety
///
/// The caller supplies descriptor and user-pointer extents valid for the
/// complete system-call operation.
#[export]
unsafe extern "C" fn __sys_recvfrom(
    fd: c_int,
    ubuf: *mut c_void,
    size: usize,
    flags: c_uint,
    address: *mut bindings::sockaddr,
    address_len: *mut c_int,
) -> c_int {
    let error = reach(Stage::RecvfromEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The zeroed message is initialized before the receive entry.
    let mut msg = unsafe { MaybeUninit::<Msghdr>::zeroed().assume_init() };
    let mut storage = MaybeUninit::<Storage>::uninit();
    if !address.is_null() {
        msg.msg_name = storage.as_mut_ptr().cast();
    }

    let error = reach(Stage::RecvfromImport);
    if error != 0 {
        return error;
    }
    // SAFETY: The user extent is checked before it is retained.
    let error = unsafe { bindings::import_ubuf(ITER_DEST as c_int, ubuf, size, &mut msg.msg_iter) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::RecvfromFd);
    if error != 0 {
        return error;
    }
    let file = match FileRef::acquire(fd) {
        Ok(file) => file,
        Err(error) => return error,
    };
    let error = reach(Stage::RecvfromSock);
    if error != 0 {
        return error;
    }
    let socket = match file.socket() {
        Ok(socket) => socket,
        Err(error) => return error,
    };

    let error = reach(Stage::RecvfromFlags);
    if error != 0 {
        return error;
    }
    // SAFETY: The file reference remains live under the descriptor guard.
    let flags = if unsafe { bindings::rust_helper_socket_file_nonblock(file.file) } {
        flags | MSG_DONTWAIT
    } else {
        flags
    };

    let error = reach(Stage::RecvfromDispatch);
    if error != 0 {
        return error;
    }
    // SAFETY: The complete message is initialized and the socket is live.
    let result = unsafe { sock_recvmsg(socket, &mut msg, flags as c_int) };
    if result < 0 || address.is_null() {
        return result;
    }

    let error = reach(Stage::RecvfromAddress);
    if error != 0 {
        return error;
    }
    // SAFETY: The protocol filled local storage and the caller supplied both
    // user output extents.
    let error = unsafe {
        bindings::rust_helper_socket_move_addr_to_user(
            storage.as_mut_ptr(),
            msg.msg_namelen,
            address.cast(),
            address_len.cast(),
        )
    };
    if error < 0 {
        error
    } else {
        result
    }
}

/// Dispatches an imported message to the protocol.
///
/// # Safety
///
/// `socket` and `msg` must remain live for the complete operation. `used_address`
/// must either be null or point to writable destination cache storage.
unsafe fn sendmsg_core(
    socket: *mut Socket,
    msg: *mut Msghdr,
    flags: c_uint,
    used_address: *mut UsedAddress,
    allowed_msghdr_flags: c_uint,
) -> c_int {
    let error = reach(Stage::SendmsgEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The caller guarantees a live socket for the complete operation.
    let mut control = SendControl::new(unsafe { (*socket).sk });
    // SAFETY: The live message retains its control extent.
    let flags = match unsafe { control.prepare(msg, flags, allowed_msghdr_flags) } {
        Ok(flags) => flags,
        Err(error) => return error,
    };

    let error = reach(Stage::SendmsgInternalFlags);
    if error != 0 {
        return error;
    }
    let mut flags = flags & !MSG_INTERNAL_SENDMSG_FLAGS;
    // SAFETY: The message remains live for this state update.
    unsafe { (*msg).msg_flags = flags };

    let error = reach(Stage::SendmsgNonblock);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket retains its file.
    if unsafe { socket_nonblock(socket) } {
        flags |= MSG_DONTWAIT;
        // SAFETY: The same live message receives the nonblocking flag.
        unsafe { (*msg).msg_flags = flags };
    }

    // SAFETY: The destination cache and current message remain live.
    let duplicate = unsafe {
        !used_address.is_null()
            && !(*msg).msg_name.is_null()
            && (*used_address).name_len == (*msg).msg_namelen as c_uint
            && bindings::memcmp(
                ptr::addr_of!((*used_address).name).cast(),
                (*msg).msg_name,
                (*used_address).name_len as usize,
            ) == 0
    };

    let error = if duplicate {
        let error = reach(Stage::SendmsgDuplicate);
        if error != 0 {
            return error;
        }
        let error = reach(Stage::SendmsgNosec);
        if error != 0 {
            return error;
        }
        // SAFETY: A matching successful address permits the cached LSM
        // decision and the same live protocol callback.
        unsafe { sock_sendmsg_nosec(socket, msg) }
    } else {
        // SAFETY: The same live message now enters the security decision.
        unsafe { __sock_sendmsg(socket, msg) }
    };

    if !used_address.is_null() && error >= 0 {
        let error = reach(Stage::SendmsgRecordAddress);
        if error != 0 {
            return error;
        }
        // SAFETY: The live message and destination cache receive the
        // successful address result.
        let name_len = unsafe {
            (*used_address).name_len = (*msg).msg_namelen as c_uint;
            (*msg).msg_namelen as c_uint
        };
        // SAFETY: The successful message remains live while its address is
        // copied into the destination cache.
        if unsafe { !(*msg).msg_name.is_null() } {
            // SAFETY: The successful message retained kernel address storage
            // for this copy, and both regions cover the saved length.
            unsafe {
                bindings::rust_helper_socket_copy_address(
                    ptr::addr_of_mut!((*used_address).name).cast(),
                    (*msg).msg_name,
                    name_len,
                );
            }
        }
        let error = reach(Stage::SendmmsgUsedStore);
        if error != 0 {
            return error;
        }
    }

    error
}

/// Dispatches a user message through a live socket.
///
/// # Safety
///
/// `socket`, `user_msg`, and `msg` must remain live for the complete
/// operation. `used_address` must either be null or point to writable
/// destination cache storage.
unsafe fn sendmsg_from_user(
    socket: *mut Socket,
    user_msg: *mut UserMsghdr,
    msg: *mut Msghdr,
    flags: c_uint,
    used_address: *mut UsedAddress,
    allowed_msghdr_flags: c_uint,
) -> c_int {
    let mut address = MaybeUninit::<Storage>::uninit();
    let mut iov_stack: [MaybeUninit<IOvec>; UIO_FASTIOV] =
        [const { MaybeUninit::uninit() }; UIO_FASTIOV];
    let mut iov = iov_stack.as_mut_ptr().cast::<IOvec>();

    // SAFETY: The local address storage remains live through message
    // dispatch and destination recording.
    unsafe { (*msg).msg_name = address.as_mut_ptr().cast() };

    // SAFETY: The user header and iovec descriptors are imported into the
    // caller-provided message storage.
    let error = unsafe {
        copy_msghdr_from_user(
            msg,
            user_msg,
            ptr::null_mut(),
            &mut iov,
            flags & MSG_CMSG_COMPAT != 0,
            false,
        )
    };
    if error != 0 {
        return error;
    }

    // SAFETY: The imported message remains live until dispatch completes.
    let result = unsafe { sendmsg_core(socket, msg, flags, used_address, allowed_msghdr_flags) };
    // SAFETY: import_iovec() returns either the local stack array or a heap
    // allocation that kfree() releases.
    unsafe { bindings::kfree(iov.cast()) };
    let _ = reach(Stage::SendmsgIovCleanup);
    result
}

/// Sends a message header already copied by a kernel caller.
///
/// # Safety
///
/// `socket` and `msg` must remain live for the complete operation.
#[export]
unsafe extern "C" fn __sys_sendmsg_sock(
    socket: *mut Socket,
    msg: *mut Msghdr,
    flags: c_uint,
) -> isize {
    let error = reach(Stage::SendmsgSockEntry);
    if error != 0 {
        return error as isize;
    }
    // SAFETY: The kernel caller supplied the complete message.
    unsafe { sendmsg_core(socket, msg, flags, ptr::null_mut(), 0) as isize }
}

/// Sends a user message header through a descriptor.
///
/// # Safety
///
/// The descriptor and user message extents must be valid for the complete
/// system-call operation.
#[export]
unsafe extern "C" fn __sys_sendmsg(
    fd: c_int,
    user_msg: *mut UserMsghdr,
    flags: c_uint,
    forbid_cmsg_compat: bool,
) -> isize {
    let error = reach(Stage::SendmsgEntry);
    if error != 0 {
        return error as isize;
    }
    let error = reach(Stage::SendmsgCompat);
    if error != 0 {
        return error as isize;
    }
    if forbid_cmsg_compat && flags & MSG_CMSG_COMPAT != 0 {
        return EINVAL as isize;
    }

    let error = reach(Stage::SendmsgFd);
    if error != 0 {
        return error as isize;
    }
    let file = match FileRef::acquire(fd) {
        Ok(file) => file,
        Err(error) => return error as isize,
    };
    let error = reach(Stage::SendmsgSock);
    if error != 0 {
        return error as isize;
    }
    let socket = match file.socket() {
        Ok(socket) => socket,
        Err(error) => return error as isize,
    };

    let error = reach(Stage::SendmsgMsghdr);
    if error != 0 {
        return error as isize;
    }
    // SAFETY: The user message is copied into this local header.
    let mut msg = unsafe { MaybeUninit::<Msghdr>::zeroed().assume_init() };
    // SAFETY: The copied header remains live for the complete send.
    unsafe { sendmsg_from_user(socket, user_msg, &mut msg, flags, ptr::null_mut(), 0) as isize }
}

/// Sends a batch of user messages through one descriptor.
///
/// # Safety
///
/// The descriptor and user message array must remain valid for the complete
/// system-call operation.
#[export]
unsafe extern "C" fn __sys_sendmmsg(
    fd: c_int,
    mmsg: *mut Mmsghdr,
    vlen: c_uint,
    mut flags: c_uint,
    forbid_cmsg_compat: bool,
) -> c_int {
    let error = reach(Stage::SendmmsgEntry);
    if error != 0 {
        return error;
    }
    let error = reach(Stage::SendmmsgCompat);
    if error != 0 {
        return error;
    }
    if forbid_cmsg_compat && flags & MSG_CMSG_COMPAT != 0 {
        return EINVAL;
    }

    let error = reach(Stage::SendmmsgClamp);
    if error != 0 {
        return error;
    }
    let vlen = vlen.min(UIO_MAXIOV);

    let error = reach(Stage::SendmmsgFd);
    if error != 0 {
        return error;
    }
    let file = match FileRef::acquire(fd) {
        Ok(file) => file,
        Err(error) => return error,
    };
    let error = reach(Stage::SendmmsgSock);
    if error != 0 {
        return error;
    }
    let socket = match file.socket() {
        Ok(socket) => socket,
        Err(error) => return error,
    };

    let error = reach(Stage::SendmmsgBatch);
    if error != 0 {
        return error;
    }
    let original_flags = flags;
    flags |= MSG_BATCH;

    let mut used_address = UsedAddress {
        name: Storage::default(),
        name_len: UINT_MAX,
    };
    let mut entry = mmsg;
    let mut datagrams = 0;
    let mut err = 0;

    while (datagrams as c_uint) < vlen {
        let error = reach(Stage::SendmmsgLast);
        if error != 0 {
            err = error;
            break;
        }
        if datagrams as c_uint == vlen - 1 {
            flags = original_flags;
        }

        let compat = flags & MSG_CMSG_COMPAT != 0;
        let user_msg = if compat {
            entry.cast::<CompatMmsghdr>().cast::<UserMsghdr>()
        } else {
            entry.cast::<UserMsghdr>()
        };
        let error = reach(Stage::SendmmsgDispatch);
        if error != 0 {
            err = error;
            break;
        }

        // SAFETY: The current batch entry is copied into one reusable local
        // message header and dispatched before the pointer advances.
        let mut msg = unsafe { MaybeUninit::<Msghdr>::zeroed().assume_init() };
        // SAFETY: The imported message and destination cache remain live for
        // this batch entry.
        err = unsafe {
            sendmsg_from_user(
                socket,
                user_msg,
                &mut msg,
                flags,
                &mut used_address,
                MSG_EOR,
            )
        };
        if err < 0 {
            break;
        }

        let error = reach(Stage::SendmmsgLengthStore);
        if error != 0 {
            err = error;
            break;
        }
        // SAFETY: The current batch entry remains in the user extent.
        let stored = unsafe {
            bindings::rust_helper_socket_sendmmsg_put_length(entry, compat, err as c_uint)
        };
        // SAFETY: The loop condition proves another entry remains in the
        // caller-provided message array.
        entry = unsafe { entry.add(1) };
        if stored != 0 {
            err = EFAULT;
            break;
        }
        err = 0;

        datagrams += 1;
        // SAFETY: The dispatch consumed the imported iterator.
        if unsafe { msg_data_left(&msg) } != 0 {
            break;
        }
        let error = reach(Stage::SendmmsgCondResched);
        if error == 0 {
            // SAFETY: This loop executes in process context.
            unsafe { bindings::rust_helper_socket_cond_resched() };
        }
    }

    if datagrams != 0 {
        datagrams
    } else {
        err
    }
}

/// Receives one imported message from a live socket.
///
/// # Safety
///
/// `socket`, `msg`, `user_msg`, and `user_addr` must remain live for the
/// complete operation. `user_addr` may be null.
unsafe fn recvmsg_core(
    socket: *mut Socket,
    msg: *mut Msghdr,
    user_msg: *mut UserMsghdr,
    user_addr: *mut bindings::sockaddr,
    flags: c_uint,
    nosec: c_int,
) -> c_int {
    let error = reach(Stage::RecvmsgState);
    if error != 0 {
        return error;
    }

    let mut address = MaybeUninit::<Storage>::uninit();
    // SAFETY: Local address storage remains live through result publication.
    let control_start = unsafe {
        (*msg).msg_name = address.as_mut_ptr().cast();
        (*msg).__bindgen_anon_1.msg_control as usize
    };
    // SAFETY: Only input flags and kernel-owned name state are initialized.
    unsafe {
        (*msg).msg_flags = flags & (MSG_CMSG_CLOEXEC | MSG_CMSG_COMPAT);
        (*msg).msg_namelen = 0;
    }

    let error = reach(Stage::RecvmsgNonblock);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket retains its file.
    let flags = if unsafe { socket_nonblock(socket) } {
        flags | MSG_DONTWAIT
    } else {
        flags
    };

    let result = if nosec != 0 {
        let error = reach(Stage::RecvmsgNosec);
        if error != 0 {
            return error;
        }
        // SAFETY: The first batch entry already made the security decision.
        unsafe { sock_recvmsg_nosec(socket, msg, flags as c_int) }
    } else {
        let error = reach(Stage::RecvmsgSecurity);
        if error != 0 {
            return error;
        }
        // SAFETY: This is the first entry and requires the security hook.
        unsafe { sock_recvmsg(socket, msg, flags as c_int) }
    };
    if result < 0 {
        return result;
    }
    let length = result;

    if !user_addr.is_null() {
        let error = reach(Stage::RecvmsgAddress);
        if error != 0 {
            return error;
        }
        // SAFETY: The protocol filled local address storage. The user output
        // fields belong to the copied message header.
        let error = unsafe {
            bindings::rust_helper_socket_recvmsg_move_addr_to_user(
                address.as_mut_ptr(),
                (*msg).msg_namelen,
                user_addr.cast(),
                user_msg,
                flags & MSG_CMSG_COMPAT != 0,
            )
        };
        if error < 0 {
            return error;
        }
    }

    let error = reach(Stage::RecvmsgFlagsStore);
    if error != 0 {
        return error;
    }
    // SAFETY: The user header and result storage remain live for publication.
    let error = unsafe {
        bindings::rust_helper_socket_recvmsg_put_flags(
            user_msg,
            flags & MSG_CMSG_COMPAT != 0,
            (*msg).msg_flags & !MSG_CMSG_COMPAT,
        )
    };
    if error != 0 {
        return EFAULT;
    }

    let error = reach(Stage::RecvmsgControlStore);
    if error != 0 {
        return error;
    }
    // SAFETY: The protocol updated the initialized control union. The pointer
    // difference is the populated extent within the user's buffer.
    let control_length =
        unsafe { ((*msg).__bindgen_anon_1.msg_control as usize).wrapping_sub(control_start) };
    // SAFETY: The user header and result storage remain live for publication.
    let error = unsafe {
        bindings::rust_helper_socket_recvmsg_put_controllen(
            user_msg,
            flags & MSG_CMSG_COMPAT != 0,
            control_length,
        )
    };
    if error != 0 {
        return EFAULT;
    }

    length
}

/// Imports and receives one user message through a live socket.
///
/// # Safety
///
/// `socket`, `user_msg`, and `msg` must remain live for the complete
/// operation.
unsafe fn recvmsg_from_user(
    socket: *mut Socket,
    user_msg: *mut UserMsghdr,
    msg: *mut Msghdr,
    flags: c_uint,
    nosec: c_int,
) -> c_int {
    let mut iov_stack: [MaybeUninit<IOvec>; UIO_FASTIOV] =
        [const { MaybeUninit::uninit() }; UIO_FASTIOV];
    let mut iov = iov_stack.as_mut_ptr().cast::<IOvec>();
    let mut user_addr: *mut bindings::sockaddr = ptr::null_mut();

    // SAFETY: The user header, output address pointer, and iovec descriptors
    // are imported into the caller-provided message storage.
    let error = unsafe {
        copy_msghdr_from_user(
            msg,
            user_msg,
            &mut user_addr,
            &mut iov,
            flags & MSG_CMSG_COMPAT != 0,
            true,
        )
    };
    if error != 0 {
        return error;
    }

    // SAFETY: The imported message remains live until receive completion.
    let result = unsafe { recvmsg_core(socket, msg, user_msg, user_addr, flags, nosec) };
    // SAFETY: import_iovec() returns either the local stack array or a heap
    // allocation that kfree() releases.
    unsafe { bindings::kfree(iov.cast()) };
    result
}

/// Receives into a message header already copied by a kernel caller.
///
/// # Safety
///
/// The socket, message, user header, and user address must remain live for
/// the complete operation.
#[export]
unsafe extern "C" fn __sys_recvmsg_sock(
    socket: *mut Socket,
    msg: *mut Msghdr,
    user_msg: *mut UserMsghdr,
    user_addr: *mut bindings::sockaddr,
    flags: c_uint,
) -> isize {
    let error = reach(Stage::RecvmsgSockEntry);
    if error != 0 {
        return error as isize;
    }
    // SAFETY: The kernel caller supplied the imported message and outputs.
    unsafe { recvmsg_core(socket, msg, user_msg, user_addr, flags, 0) as isize }
}

/// Receives a user message header through a descriptor.
///
/// # Safety
///
/// The descriptor and user message extents must be valid for the complete
/// system-call operation.
#[export]
unsafe extern "C" fn __sys_recvmsg(
    fd: c_int,
    user_msg: *mut UserMsghdr,
    flags: c_uint,
    forbid_cmsg_compat: bool,
) -> isize {
    let error = reach(Stage::RecvmsgEntry);
    if error != 0 {
        return error as isize;
    }
    let error = reach(Stage::RecvmsgCompat);
    if error != 0 {
        return error as isize;
    }
    if forbid_cmsg_compat && flags & MSG_CMSG_COMPAT != 0 {
        return EINVAL as isize;
    }

    let error = reach(Stage::RecvmsgFd);
    if error != 0 {
        return error as isize;
    }
    let file = match FileRef::acquire(fd) {
        Ok(file) => file,
        Err(error) => return error as isize,
    };
    let error = reach(Stage::RecvmsgSock);
    if error != 0 {
        return error as isize;
    }
    let socket = match file.socket() {
        Ok(socket) => socket,
        Err(error) => return error as isize,
    };

    let error = reach(Stage::RecvmsgMsghdr);
    if error != 0 {
        return error as isize;
    }
    // SAFETY: The user message is imported into this local header.
    let mut msg = unsafe { MaybeUninit::<Msghdr>::zeroed().assume_init() };
    // SAFETY: The imported message remains live for the complete receive.
    unsafe { recvmsg_from_user(socket, user_msg, &mut msg, flags, 0) as isize }
}

/// Receives a timed batch through one descriptor.
///
/// # Safety
///
/// The message array and timeout must remain valid for the complete
/// operation. Each entry must satisfy the receive entry contract.
unsafe fn do_recvmmsg(
    fd: c_int,
    mmsg: *mut Mmsghdr,
    vlen: c_uint,
    flags: c_uint,
    timeout: *mut Timespec64,
) -> c_int {
    let mut end_time = MaybeUninit::<Timespec64>::uninit();
    if !timeout.is_null() {
        // SAFETY: A nonnull timeout points to initialized local storage.
        let error = unsafe {
            bindings::poll_select_set_timeout(
                end_time.as_mut_ptr(),
                (*timeout).tv_sec,
                (*timeout).tv_nsec,
            )
        };
        if error != 0 {
            return EINVAL;
        }
    }

    let error = reach(Stage::RecvmmsgFd);
    if error != 0 {
        return error;
    }
    let file = match FileRef::acquire(fd) {
        Ok(file) => file,
        Err(error) => return error,
    };
    let error = reach(Stage::RecvmmsgSock);
    if error != 0 {
        return error;
    }
    let socket = match file.socket() {
        Ok(socket) => socket,
        Err(error) => return error,
    };

    let error = reach(Stage::RecvmmsgInitialError);
    if error != 0 {
        return error;
    }
    if flags & MSG_ERRQUEUE == 0 {
        // SAFETY: The live socket carries its pending error.
        let error = unsafe { bindings::rust_helper_socket_error((*socket).sk) };
        if error != 0 {
            return error;
        }
    }

    let mut entry = mmsg;
    let mut datagrams = 0;
    let mut err = 0;
    let mut flags = flags;

    while (datagrams as c_uint) < vlen {
        let error = reach(Stage::RecvmmsgRecv);
        if error != 0 {
            err = error;
            break;
        }
        let compat = flags & MSG_CMSG_COMPAT != 0;
        let user_msg = if compat {
            entry.cast::<CompatMmsghdr>().cast::<UserMsghdr>()
        } else {
            entry.cast::<UserMsghdr>()
        };
        // SAFETY: The zeroed message is initialized before the receive entry.
        let mut msg = unsafe { MaybeUninit::<Msghdr>::zeroed().assume_init() };
        // SAFETY: Only the first datagram enters the security hook.
        err = unsafe {
            recvmsg_from_user(
                socket,
                user_msg,
                &mut msg,
                flags & !MSG_WAITFORONE,
                datagrams,
            )
        };
        if err < 0 {
            break;
        }

        let error = reach(Stage::RecvmmsgLengthStore);
        if error != 0 {
            err = error;
            break;
        }
        // SAFETY: The current batch entry remains in the user extent.
        let stored = unsafe {
            bindings::rust_helper_socket_sendmmsg_put_length(entry, compat, err as c_uint)
        };
        // SAFETY: The loop condition proves another entry remains in the
        // caller-provided message array.
        entry = unsafe { entry.add(1) };
        if stored != 0 {
            err = EFAULT;
            break;
        }
        err = 0;
        datagrams += 1;

        let error = reach(Stage::RecvmmsgWaitforone);
        if error != 0 {
            err = error;
            break;
        }
        if flags & MSG_WAITFORONE != 0 {
            flags |= MSG_DONTWAIT;
        }

        if !timeout.is_null() {
            let error = reach(Stage::RecvmmsgTimeout);
            if error != 0 {
                err = error;
                break;
            }
            let mut now = MaybeUninit::<Timespec64>::uninit();
            // SAFETY: The local time storage is writable.
            unsafe { bindings::ktime_get_ts64(now.as_mut_ptr()) };
            // SAFETY: Both time values are initialized and the result is
            // written into the caller-provided timeout.
            unsafe {
                bindings::rust_helper_socket_timespec_sub(timeout, end_time.as_ptr(), now.as_ptr());
            }
            // SAFETY: A nonnull timeout points to writable local time storage.
            if unsafe { (*timeout).tv_sec < 0 } {
                // SAFETY: The caller-provided timeout is writable.
                unsafe {
                    (*timeout).tv_sec = 0;
                    (*timeout).tv_nsec = 0;
                }
                break;
            }
            // SAFETY: A nonnull timeout points to initialized local time
            // storage.
            if unsafe { (*timeout).tv_nsec == 0 && (*timeout).tv_sec == 0 } {
                break;
            }
        }

        let error = reach(Stage::RecvmmsgOob);
        if error != 0 {
            err = error;
            break;
        }
        if msg.msg_flags & MSG_OOB != 0 {
            break;
        }
        let error = reach(Stage::RecvmmsgCondResched);
        if error == 0 {
            // SAFETY: This loop executes in process context.
            unsafe { bindings::rust_helper_socket_cond_resched() };
        }
    }

    if err == 0 {
        return datagrams;
    }
    if datagrams == 0 {
        return err;
    }
    if err != EAGAIN {
        let error = reach(Stage::RecvmmsgStoreError);
        if error != 0 {
            return error;
        }
        // SAFETY: The live socket records the deferred partial error.
        unsafe { bindings::rust_helper_socket_set_error((*socket).sk, err) };
    }
    datagrams
}

/// Receives a timed batch of messages through one descriptor.
///
/// # Safety
///
/// The descriptor, user message array, and timeout extents must remain valid
/// for the complete system-call operation.
#[export]
unsafe extern "C" fn __sys_recvmmsg(
    fd: c_int,
    mmsg: *mut Mmsghdr,
    vlen: c_uint,
    flags: c_uint,
    timeout: *mut KernelTimespec,
    timeout32: *mut OldTimespec32,
) -> c_int {
    let error = reach(Stage::RecvmmsgEntry);
    if error != 0 {
        return error;
    }

    let mut timeout_sys = MaybeUninit::<Timespec64>::uninit();
    let mut timed = false;
    if !timeout.is_null() || !timeout32.is_null() {
        let error = reach(Stage::RecvmmsgGetTimeout);
        if error != 0 {
            return error;
        }
        if !timeout.is_null() {
            // SAFETY: The kernel timespec user extent is copied.
            if unsafe { bindings::get_timespec64(timeout_sys.as_mut_ptr(), timeout) } != 0 {
                return EFAULT;
            }
        }
        if !timeout32.is_null() {
            // SAFETY: The old 32-bit timespec user extent is copied.
            if unsafe { bindings::get_old_timespec32(timeout_sys.as_mut_ptr(), timeout32.cast()) }
                != 0
            {
                return EFAULT;
            }
        }
        timed = true;
    }

    let error = reach(Stage::RecvmmsgDispatch);
    if error != 0 {
        return error;
    }
    // SAFETY: The descriptor, message array, and local timeout remain live
    // for the complete receive.
    let datagrams = unsafe {
        do_recvmmsg(
            fd,
            mmsg,
            vlen,
            flags,
            if timed {
                timeout_sys.as_mut_ptr()
            } else {
                ptr::null_mut()
            },
        )
    };
    if !timed || datagrams <= 0 {
        return datagrams;
    }

    let error = reach(Stage::RecvmmsgPutTimeout);
    if error != 0 {
        return error;
    }
    if !timeout.is_null() {
        // SAFETY: The timeout storage is initialized and the user extent is
        // valid for the complete system call.
        if unsafe { bindings::put_timespec64(timeout_sys.as_ptr(), timeout) } != 0 {
            return EFAULT;
        }
    }
    if !timeout32.is_null() {
        // SAFETY: The timeout storage is initialized and the user extent is
        // valid for the complete system call.
        if unsafe { bindings::put_old_timespec32(timeout_sys.as_ptr(), timeout32.cast()) } != 0 {
            return EFAULT;
        }
    }
    datagrams
}

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
/// Resets native test counters.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_socket_sendmsg_recvmsg_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
/// Arms the next native failure stage.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage. The caller must
/// serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_socket_sendmsg_recvmsg_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
/// Returns one native stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_socket_sendmsg_recvmsg_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)]
/// Returns the native injected-failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_socket_sendmsg_recvmsg_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
