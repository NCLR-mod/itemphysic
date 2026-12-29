//! 掉落物的物理：投掷时按视角方向与力度抛出，之后每 tick 读一次真实速度，
//! 加一点空气阻力，落地（原版把竖直速度清零的那一下）再弹一下并按摩擦滑停。
//!
//! 原版 ItemPhysic 是客户端自己算位置再同步，这里改走服务端的
//! `Entity.setDeltaMovement`（`EntityRef::set_velocity`）：物理仍在原版引擎里跑，
//! 我们只改速度，所以落地、堆叠、水面都还是原版那套，不会穿墙。

use std::sync::Mutex;

use mod_api::{EntityRef, ItemTossEvent, ServerHost};

use crate::menu_data::MOD_ID;

struct Tracked {
    entity: EntityRef,
    prev_vy: f64,
    bounced: bool,
    ticks: u32,
}

static TRACKED: Mutex<Vec<Tracked>> = Mutex::new(Vec::new());

fn lock() -> std::sync::MutexGuard<'static, Vec<Tracked>> {
    TRACKED.lock().unwrap_or_else(|e| e.into_inner())
}

/// 服务端读设置只能拿到原始字符串（`setting_bool` 这些 getter 只在客户端）。
fn flag(host: &dyn ServerHost, key: &str, default: bool) -> bool {
    match host.setting(MOD_ID, key) {
        Some(v) => v == "true" || v == "1",
        None => default,
    }
}

fn num(host: &dyn ServerHost, key: &str, default: f64) -> f64 {
    host.setting(MOD_ID, key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(default)
}

fn track(entity: EntityRef, prev_vy: f64) {
    let mut list = lock();
    list.push(Tracked { entity, prev_vy, bounced: false, ticks: 0 });
    list.retain(|t| t.ticks < 240);
}

/// 丢出物品：把原版那点固定的小速度换成正对视角的方向 × 力度 + 上抬。
pub fn toss(host: &mut dyn ServerHost, event: &ItemTossEvent) {
    if !flag(host, "enabled", true) || flag(host, "stable", true) {
        return;
    }
    let custom = flag(host, "customthrow", false);
    let bounce = flag(host, "bounce", false);
    let drag = num(host, "friction", 0.0).clamp(0.0, 0.9);
    if !custom && !bounce && drag == 0.0 { return; }
    let entity = event.item.entity();

    if !custom {
        track(entity, 0.0);
        return;
    }

    let power = num(host, "power", 0.35).clamp(0.05, 1.2);
    let lift = num(host, "lift", 0.12).clamp(0.0, 0.4);

    let view = host
        .player(event.player)
        .and_then(|p| p.entity().view_vector(host));
    let Some(view) = view else {
        track(entity, 0.0);
        return;
    };
    let v = [view[0] * power, view[1] * power + lift, view[2] * power];
    // 刚造出来还没进世界时这次写入可能不生效，下一 tick 还会补一次。
    let _ = entity.set_velocity(host, v);
    if bounce || drag > 0.0 { track(entity, v[1]); }
}

/// 每 tick 追一次：空气阻力、落地弹跳、地面摩擦。
pub fn tick(host: &mut dyn ServerHost) {
    if !flag(host, "enabled", true) || flag(host, "stable", true) {
        lock().clear();
        return;
    }
    let drag = num(host, "friction", 0.0).clamp(0.0, 0.9);
    let bounce = flag(host, "bounce", false);
    if !bounce && drag == 0.0 { lock().clear(); return; }
    let bounce_power = num(host, "bouncepower", 0.22).clamp(0.0, 0.6);

    let mut list = lock();
    let mut i = 0;
    while i < list.len() {
        let mut done = false;
        {
            let t = &mut list[i];
            t.ticks += 1;
            if t.ticks > 240 {
                done = true;
            } else if let Some(vel) = t.entity.velocity(host) {
                let mut v = vel;
                let horizontal = (v[0] * v[0] + v[2] * v[2]).sqrt();
                // 空气阻力：水平速度每 tick 衰减一点（原版物品几乎不减速）。
                let air = 1.0 - drag * 0.02;
                v[0] *= air;
                v[2] *= air;
                // 刚落地：原版把竖直速度收成 0 —— 就这一下按弹跳力度反弹一次。
                if bounce && !t.bounced && t.prev_vy < -0.06 && v[1].abs() < 0.02 {
                    v[0] *= 1.0 - drag * 0.4;
                    v[2] *= 1.0 - drag * 0.4;
                    v[1] = bounce_power;
                    t.bounced = true;
                }
                // 已经躺着滑：慢慢停住，停下就不再插手。
                if (t.bounced || !bounce) && v[1].abs() < 0.02 && horizontal < 0.004 {
                    done = true;
                }
                t.prev_vy = v[1];
                if !done && v != vel { let _ = t.entity.set_velocity(host, v); }
            } else {
                done = true;
            }
        }
        if done {
            // Move the last element into the removed slot without importing the
            // separately linked Vec::swap_remove assertion helper on NCLR iOS.
            if let Some(last) = list.pop() {
                if let Some(slot) = list.get_mut(i) {
                    *slot = last;
                }
            }
        } else {
            i += 1;
        }
    }
}

