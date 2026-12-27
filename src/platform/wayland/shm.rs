use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::io::FromRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use memmap2::MmapMut;
use wayland_client::protocol::{wl_buffer, wl_shm};
use wayland_client::QueueHandle;

use super::state::State;

pub struct ShmBuffer {
    _file: File,
    mmap: MmapMut,
    pub buffer: wl_buffer::WlBuffer,
    size: usize,
    /// False while the compositor may still be reading this buffer.
    released: Arc<AtomicBool>,
}

impl ShmBuffer {
    pub fn new(shm: &wl_shm::WlShm, qh: &QueueHandle<State>, width: u32, height: u32) -> Self {
        let stride = width as i32 * 4;
        let size = (stride * height as i32) as usize;
        let file = tempfile_shm(size).expect("shm file");
        let mmap = unsafe { MmapMut::map_mut(&file).expect("mmap") };
        let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
        let released = Arc::new(AtomicBool::new(true));
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            stride,
            wl_shm::Format::Argb8888,
            qh,
            released.clone(),
        );
        Self {
            _file: file,
            mmap,
            buffer,
            size,
            released,
        }
    }

    /// Mark this buffer as in use after attaching/committing it.
    pub fn mark_in_flight(&self) {
        self.released.store(false, Ordering::SeqCst);
    }

    pub fn is_released(&self) -> bool {
        self.released.load(Ordering::SeqCst)
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.mmap[..self.size]
    }
}

fn tempfile_shm(size: usize) -> std::io::Result<File> {
    use std::ffi::CString;
    use std::os::fd::IntoRawFd;

    let name = CString::new(format!("/rustpaper-{}", std::process::id())).unwrap();
    let fd = nix::sys::mman::shm_open(
        name.as_c_str(),
        nix::fcntl::OFlag::O_RDWR | nix::fcntl::OFlag::O_CREAT | nix::fcntl::OFlag::O_EXCL,
        nix::sys::stat::Mode::from_bits_truncate(0o600),
    )
    .map_err(|e| std::io::Error::from_raw_os_error(e as i32))?;
    let _ = nix::sys::mman::shm_unlink(name.as_c_str());
    let file = unsafe { File::from_raw_fd(fd.into_raw_fd()) };
    file.set_len(size as u64)?;
    Ok(file)
}
