//! ItemPhysic Lite-style client visual effect using NCLR's entity renderer API.
//! Presentation is independent of the server's item movement and pickup logic.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use mod_api::{
    BlockEntityDrawContext, ClientHost, EntityRenderState,
    EntityRenderer, ItemDisplayContext, ItemKey,
};
use crate::{menu_data::MOD_ID, pose};

// The iOS guest API supports the item renderer, but not render-state modifier callbacks.
// Sample only IDs the renderer actually saw, from a supported client tick hook.
static SEEN: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static RESTING: LazyLock<Mutex<HashMap<u32, bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static ENABLED: AtomicBool = AtomicBool::new(true);
static STABLE: AtomicBool = AtomicBool::new(true);
static BLOCKS: LazyLock<Mutex<HashMap<ItemKey, bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static PENDING: LazyLock<Mutex<HashSet<ItemKey>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Resolve only models actually seen and bound the client tick work.
pub(crate) fn tick(host: &dyn ClientHost) {
    let active = host.on(MOD_ID) && host.setting_bool("enabled").unwrap_or(true);
    ENABLED.store(active, Ordering::Relaxed);
    let stable = host.setting_bool("stable").unwrap_or(true);
    STABLE.store(stable, Ordering::Relaxed);
    let seen = std::mem::take(&mut *SEEN.lock().unwrap_or_else(|e| e.into_inner()));
    if !active || !host.playing() {
        RESTING.lock().unwrap_or_else(|e| e.into_inner()).clear();
        return;
    }
    // Each cached observation lasts only until the next client tick. No persistent ID state.
    let resting: HashMap<_, _> = seen.into_iter().filter(|_| !stable).take(512).filter_map(|id| {
        let entity = host.entity(id)?;
        let grounded = entity.on_ground(host) == Some(true)
            || entity.velocity(host).is_none_or(|v| v.iter().all(|n| n.abs() < 0.01));
        Some((id, grounded))
    }).collect();
    *RESTING.lock().unwrap_or_else(|e| e.into_inner()) = resting;
    let keys: Vec<_> = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<_> = pending.iter().take(16).copied().collect();
        for key in &keys { pending.remove(key); }
        keys
    };
    let resolved: Vec<_> = keys.into_iter().map(|key| (key, host.item_block(key).is_some())).collect();
    BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).extend(resolved);
}

fn block_model(key: ItemKey) -> bool {
    if let Some(block) = BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied() {
        return block;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).insert(key);
    false
}

pub(crate) struct DropRenderer;
impl EntityRenderer for DropRenderer {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(item) = entity.item.as_ref() else { return Ok(()); };
        let Some(stack) = item.stack.as_ref() else { return Ok(()); };
        let block = block_model(stack.item());
        let count = pose::copies(stack.count());
        let enabled = ENABLED.load(Ordering::Relaxed);
        // Missing motion snapshot safely defaults to a resting pose.
        let grounded = if enabled && !STABLE.load(Ordering::Relaxed) {
            SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(entity.id);
            RESTING.lock().unwrap_or_else(|e| e.into_inner()).get(&entity.id).copied().unwrap_or(true)
        } else { true };
        let tilt = pose::tilt(entity.age, entity.id, grounded, block);
        let (model_y, clearance) = pose::center(block, tilt);
        let yaw = pose::heading(entity.id);
        for copy in 0..count {
            let angle = yaw + copy as f32 * 137.5;
            let (sin, cos) = angle.to_radians().sin_cos();
            let radius = if copy == 0 { 0.0 } else { 0.065 + (copy % 2) as f32 * 0.025 };
            draw.push();
            if enabled {
                // Use feet as origin: no vanilla hovering. Flat stacks overlap in thin layers;
                // block copies get a little extra height to avoid coplanar faces.
                let layer = copy as f32 * if block { 0.014 } else { 0.035 };
                draw.translate([cos * radius, clearance + layer, sin * radius]);
                draw.rotate_about([0.0, 1.0, 0.0], angle, [0.0; 3]);
                draw.rotate_about([1.0, 0.0, 0.0], tilt, [0.0; 3]);
                draw.translate([0.0, -model_y, 0.0]);
            } else {
                // Renderer registration is fixed at startup. Reproduce the familiar vanilla
                // bob and spin while the effect is disabled, without trapping the renderer.
                let bob = (entity.age / 10.0 + item.bob_offset).sin() * 0.1 + 0.1;
                let spin = (entity.age / 20.0 + item.bob_offset).to_degrees();
                let rest = if block { 0.0 } else { 0.1875 };
                draw.translate([cos * radius, bob + rest, sin * radius]);
                draw.rotate_about([0.0, 1.0, 0.0], spin, [0.0; 3]);
            }
            let _ = draw.item(stack, ItemDisplayContext::Ground, None, entity.id as i32);
            draw.pop();
        }
        Ok(())
    }
}
