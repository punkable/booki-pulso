//! Keep one shared-mode output stream for consecutive preview blocks.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::Duration,
};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

pub(super) struct Output {
    sender: SyncSender<Vec<u8>>,
    stopped: Arc<AtomicBool>,
}
impl Output {
    pub fn start() -> Self {
        let (sender, rx) = mpsc::sync_channel(2);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        std::thread::spawn(move || {
            let _ = render(rx, &stop);
            stop.store(true, Ordering::Release);
        });
        Self { sender, stopped }
    }
    pub fn failed(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    pub fn queue(&self, mut bytes: Vec<u8>, ms: u64) {
        bytes.resize(ms as usize * 192, 0);
        if self.sender.try_send(bytes).is_err() {
            self.stopped.store(true, Ordering::Release)
        }
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
    }
}
fn render(rx: Receiver<Vec<u8>>, stop: &AtomicBool) -> Result<(), Box<dyn std::error::Error>> {
    windows_core::init_mta()?;
    let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
    let mut client = device.get_iaudioclient()?;
    let format = WaveFormat::new(16, 16, SampleType::Int, 48000, 2, None);
    client.initialize_client(
        &format,
        Direction::Render,
        StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: 500000,
        },
        None,
    )?;
    let output = client.get_audiorenderclient()?;
    let mut started = false;
    while let Ok(block) = rx.recv() {
        let mut data = block.as_slice();
        while !data.is_empty() && !stop.load(Ordering::Acquire) {
            let n = (client.get_available_space_in_frames()? as usize * 4).min(data.len());
            if n == 0 {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            output.write_to_device(&data[..n], None)?;
            if !started {
                client.start_stream()?;
                started = true;
            }
            data = &data[n..];
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
    }
    if started {
        client.stop_stream()?;
    }
    Ok(())
}
