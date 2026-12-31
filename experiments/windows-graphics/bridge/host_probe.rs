//! Host-only example for the archived bridgevm-hvf crate. No VM, surface or queue work.
use bridgevm_hvf::venus_backend::ThreadedVenusBackend;
use bridgevm_hvf::virtio_gpu_3d::{CompletedFence, CreateBlobArgs, VirtioGpu3dBackend};
use std::time::{Duration, Instant};

const SIZE: usize = 16 * 1024;

fn main() -> Result<(), String> {
    let mut gpu = ThreadedVenusBackend::new()?;
    let mut ids = Vec::new();
    for i in 0..gpu.capset_count() {
        let cap = gpu.capset_info(i).ok_or("missing capset")?;
        eprintln!("capset {cap:?}");
        ids.push(cap.capset_id);
        if cap.capset_id == 7 && (cap.max_version, cap.max_size) != (0, 60) {
            return Err("unexpected Neptune ABI".into());
        }
    }
    if ids != [4, 1, 2, 7] || gpu.capset(7, 1).is_some() {
        return Err("missing capsets or invalid version accepted".into());
    }
    let caps = gpu.capset(7, 0).ok_or("no Neptune")?;
    if caps.len() != 60
        || caps[..8] != [2, 0, 0, 0, 0xb6, 0, 0, 0]
        || caps[8..].iter().any(|&x| x != 0)
    {
        return Err(format!("unexpected DXMT caps: {caps:?}"));
    }
    if !gpu.ctx_create(1, 2, b"virgl-shadow-win32") {
        return Err("VirGL2 shadow context failed".into());
    }
    if !gpu.ctx_create(4, 4, b"cw-local-venus") {
        return Err("Venus context failed".into());
    }
    let venus_map = check_blob(&mut gpu, 4, 8)?;
    gpu.ctx_destroy(4);
    if !gpu.ctx_create(7, 7, b"cw-local-npt") {
        return Err("Neptune context failed".into());
    }
    let npt_map = check_blob(&mut gpu, 7, 9)?;
    let expected = CompletedFence {
        ctx_id: 7,
        ring_idx: 0,
        fence_id: 41,
    };
    if !gpu.create_fence(7, 0, expected.fence_id) {
        return Err("fence post failed".into());
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let done = gpu.drain_completed_fences();
        if done == [expected] {
            break;
        }
        if !done.is_empty() || Instant::now() >= deadline {
            return Err("unexpected or missing CPU fence".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    gpu.ctx_destroy(7);
    gpu.ctx_destroy(1);
    drop(gpu);
    println!(
        "CW_BRIDGE {}",
        serde_json::json!({
            "capsets": ids, "wire": caps[0], "flags": caps[4], "cap_bytes": caps.len(),
            "shadow_context": true, "neptune_context": true, "venus_context": true,
            "remap_bytes_each": SIZE, "neptune_map_info": npt_map, "venus_map_info": venus_map,
            "cpu_fence": expected.fence_id
        })
    );
    Ok(())
}

fn check_blob(
    gpu: &mut ThreadedVenusBackend,
    ctx_id: u32,
    resource_id: u32,
) -> Result<u32, String> {
    if !gpu.create_blob(CreateBlobArgs {
        ctx_id,
        resource_id,
        blob_mem: 2,
        blob_flags: 1,
        blob_id: 0,
        size: SIZE as u64,
        iovecs: &[],
    }) {
        return Err("worker HOST3D blob failed".into());
    }
    // The synthetic resource is private and never submitted to a GPU. Read
    // both ends via a second mapping, without assuming a stable host address.
    let mut map_info = 0;
    for write in [true, false] {
        let view = gpu.map_blob(resource_id).ok_or("map failed")?;
        if view.host_ptr.is_null() || view.size != SIZE {
            return Err("wrong mapping size".into());
        }
        map_info = view.map_info;
        for (index, byte) in [(0, 0xa7u8), (SIZE - 1, 0x5c)] {
            // SAFETY: both indices are in this live, exclusive map.
            unsafe {
                let p = view.host_ptr.add(index);
                if write {
                    p.write_volatile(byte);
                } else if p.read_volatile() != byte {
                    return Err("remap mismatch".into());
                }
            }
        }
        gpu.unmap_blob(resource_id);
    }
    gpu.destroy_resource(resource_id);
    Ok(map_info)
}
