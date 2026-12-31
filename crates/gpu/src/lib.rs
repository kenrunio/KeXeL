//! The graphics card, through Vulkan, in double precision.
use engine::accel::{Accel, Job, Pick};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use wgpu::*;

pub struct Card { name: String, dev: Device, queue: Queue, pipe: ComputePipeline, layout: BindGroupLayout, kept: Mutex<HashMap<u64, Arc<Buffer>>>, most: u64 }

impl Card {
    /// The fastest card that can do double precision, once it has proved it gets sums right.
    pub fn find() -> Result<Card, String> {
        let inst = Instance::new(InstanceDescriptor { backends: Backends::VULKAN, ..InstanceDescriptor::new_without_display_handle() });
        let ad = pollster::block_on(inst.request_adapter(&RequestAdapterOptions { power_preference: PowerPreference::HighPerformance, ..Default::default() })).map_err(|e| format!("No graphics card answered: {e}"))?;
        let name = ad.get_info().name;
        if !ad.features().contains(Features::SHADER_F64) { return Err(format!("{name} cannot do double precision")); }
        let has = ad.limits();
        let lim = Limits { max_storage_buffer_binding_size: has.max_storage_buffer_binding_size, max_buffer_size: has.max_buffer_size, ..Limits::default() };
        let most = (has.max_storage_buffer_binding_size as u64).min(has.max_buffer_size).min(1 << 30);
        let (dev, queue) = pollster::block_on(ad.request_device(&DeviceDescriptor { label: None, required_features: Features::SHADER_F64, required_limits: lim, ..Default::default() })).map_err(|e| format!("{name} could not be started: {e}"))?;
        // A card that is unplugged or reset must not take the program down with it.
        dev.on_uncaptured_error(Arc::new(|e| eprintln!("graphics card: {e}")));
        let module = dev.create_shader_module(include_wgsl!("totals.wgsl"));
        if let Some(m) = pollster::block_on(module.get_compilation_info()).messages.into_iter().find(|m| m.message_type == CompilationMessageType::Error) { return Err(format!("{name} would not load the calculation program: {}", m.message)); }
        let pipe = dev.create_compute_pipeline(&ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        let layout = pipe.get_bind_group_layout(0);
        let c = Card { name, dev, queue, pipe, layout, kept: Default::default(), most };
        let r: Vec<u32> = (0..5000).map(|i| i * 7919 % 5000).collect(); let v: Vec<f64> = (0..5000).map(|i| i as f64 / 3.0).collect(); let b: Vec<u32> = (0..100).flat_map(|i| [i * 10, 3000 + i]).collect();
        let got = c.totals(&Job { ranks: vec![(1, &r)], bounds: b.clone(), questions: 100, sum: Some((2, &v)), pick: Pick::Total }).ok_or("The graphics card did not answer its test")?;
        for (q, (s, n)) in got.iter().enumerate() { let (lo, hi) = (b[2 * q], b[2 * q + 1]); let (mut t, mut k) = (0.0, 0); for i in 0..5000 { if r[i] >= lo && r[i] <= hi { t += v[i]; k += 1 } } if t != *s || k != *n { eprintln!("question {q}: card {s:?} of {n}, processor {t:?} of {k}"); return Err(format!("{} gave a wrong answer in its test, so it is not used", c.name)); } }
        c.kept.lock().unwrap().clear(); Ok(c)
    }
    fn buf(&self, size: u64, usage: BufferUsages) -> Buffer { self.dev.create_buffer(&BufferDescriptor { label: None, size: size.max(16), usage, mapped_at_creation: false }) }
    fn send(&self, d: &[u8]) -> Buffer { let b = self.buf(d.len() as u64, BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC); self.queue.write_buffer(&b, 0, d); b }
    /// A column that is already on the card is not sent again.
    fn keep(&self, id: u64, d: &[u8]) -> Arc<Buffer> { let mut k = self.kept.lock().unwrap(); if let Some(b) = k.get(&id) { return b.clone(); } if k.len() > 16 { k.clear() } let b = Arc::new(self.send(d)); k.insert(id, b.clone()); b }
    fn read(&self, b: &Buffer) -> Option<Vec<u8>> {
        let s = b.slice(..); let (tx, rx) = std::sync::mpsc::channel(); s.map_async(MapMode::Read, move |r| { let _ = tx.send(r.is_ok()); });
        self.dev.poll(PollType::wait_indefinitely()).ok()?; if !rx.recv().ok()? { return None; }
        let v = s.get_mapped_range().ok()?.to_vec(); b.unmap(); Some(v)
    }
}
impl Accel for Card {
    fn name(&self) -> String { self.name.clone() }
    fn totals(&self, j: &Job) -> Option<Vec<(f64, u32)>> {
        let (n, k, q) = (j.ranks.first()?.1.len(), j.ranks.len(), j.questions); if k > 5 || (n * k * 4) as u64 > self.most || (n * 8) as u64 > self.most || (q * 8 * k) as u64 > self.most { return None; }
        let one: Vec<Arc<Buffer>> = j.ranks.iter().map(|(id, r)| self.keep(*id, bytemuck::cast_slice(r))).collect();
        let all = if k == 1 { one[0].clone() } else { Arc::new(self.buf((n * k * 4) as u64, BufferUsages::STORAGE | BufferUsages::COPY_DST)) };
        let vals = match &j.sum { Some((id, v)) => self.keep(*id, bytemuck::cast_slice(v)), None => Arc::new(self.send(&[0; 16])) };
        let bounds = self.send(bytemuck::cast_slice(&j.bounds));
        let (sz, cz) = ((q * 8) as u64, (q * 4) as u64); let out = BufferUsages::STORAGE | BufferUsages::COPY_SRC; let (sums, counts) = (self.buf(sz, out), self.buf(cz, out));
        let back = self.buf(sz + cz, BufferUsages::MAP_READ | BufferUsages::COPY_DST);
        // Windows resets a card that is busy for two seconds, so long work goes in short pieces.
        let step = ((4e9 / (n * k) as f64) as usize / 64 * 64).clamp(64, 64 * 65535); let mut first = 0;
        while first < q {
            let mut enc = self.dev.create_command_encoder(&Default::default());
            if first == 0 && k > 1 { for (i, b) in one.iter().enumerate() { enc.copy_buffer_to_buffer(b, 0, &all, (i * n * 4) as u64, (n * 4) as u64) } }
            let shape = self.buf(16, BufferUsages::UNIFORM | BufferUsages::COPY_DST); self.queue.write_buffer(&shape, 0, bytemuck::cast_slice(&[n as u32, k as u32, first as u32, match (&j.sum, j.pick) { (None, _) => 0u32, (_, Pick::Total) => 1, (_, Pick::Max) => 2, (_, Pick::Min) => 3 }]));
            let g = self.dev.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.layout, entries: &[
                BindGroupEntry { binding: 0, resource: shape.as_entire_binding() }, BindGroupEntry { binding: 1, resource: all.as_entire_binding() }, BindGroupEntry { binding: 2, resource: bounds.as_entire_binding() },
                BindGroupEntry { binding: 3, resource: vals.as_entire_binding() }, BindGroupEntry { binding: 4, resource: sums.as_entire_binding() }, BindGroupEntry { binding: 5, resource: counts.as_entire_binding() }] });
            { let mut p = enc.begin_compute_pass(&Default::default()); p.set_pipeline(&self.pipe); p.set_bind_group(0, &g, &[]); p.dispatch_workgroups(((q - first).min(step) as u32).div_ceil(64), 1, 1); }
            first += step; if first >= q { enc.copy_buffer_to_buffer(&sums, 0, &back, 0, sz); enc.copy_buffer_to_buffer(&counts, 0, &back, sz, cz); }
            self.queue.submit([enc.finish()]);
            // Esc is looked for between the pieces: the one on the card finishes, and no more are sent.
            if first < q { self.dev.poll(PollType::wait_indefinitely()).ok()?; if engine::calc::STOP.load(std::sync::atomic::Ordering::Relaxed) { return None; } }
        }
        let d = self.read(&back)?; let s: Vec<f64> = bytemuck::pod_collect_to_vec(&d[..sz as usize]); let c: Vec<u32> = bytemuck::pod_collect_to_vec(&d[sz as usize..(sz + cz) as usize]);
        Some(s.into_iter().zip(c).collect())
    }
}
