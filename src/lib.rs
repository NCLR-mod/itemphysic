//! ItemPhysic Lite 风格的 NCLR/Horizon 移植：空中翻滚、落地平躺，以及可选的投掷物理。
//!
//! 原版是 1.8.9 Forge 的客户端模组（CreativeMD），这里保持模组名与 id（`itemphysic`）。
//! 原版在客户端自算位置并同步；Horizon 的模组 API 不给客户端改实体位移，所以这一版把
//! 物理放在服务端，用 `entity_set_velocity` 改速度、让原版引擎继续做碰撞——落地、堆叠、
//! 水面都还是原版那套，不会穿墙。
//!
//! 功能菜单：**按右方括号 `]` 打开**（键位可在 设置 > 控制 里改）。

mod hotkey;
mod menu;
mod menu_data;
mod physics;
mod pose;
mod render;

use std::sync::Arc;

use mod_api::{
    ClientHost, ClientTickPreEvent, Flow, Hooks, ItemTossEvent,
    KeyConflictContext, KeyRegistration, Registrar, RegistrationContext,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, ServerHost,
    ServerTickEvent, ServerTickPhase, TouchInputEvent,
    RegisterEntityRenderersEvent,
};

use menu_data::MOD_ID;

use mod_api::InputKeyEvent;

#[derive(Default)]
pub struct ItemPhysic;

#[mod_api::horizon_mod]
impl Hooks for ItemPhysic {
    fn register(&self, registrar: &mut dyn Registrar, _cx: &RegistrationContext) {
        registrar.register_key_mapping(
            KeyRegistration::new("menu", "key.keyboard.right.bracket")
                .label("打开物品物理掉落设置")
                .category("物品物理掉落")
                .context(KeyConflictContext::InGame),
        );
        for row in menu_data::ROWS {
            let _ = registrar.register_setting(menu::spec_of(row));
        }
    }

    fn register_entity_renderers(&self, _cx: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        event.renderers.register("minecraft:item".into(), Arc::new(render::DropRenderer));
    }

    fn item_toss(&self, host: &mut dyn ServerHost, event: &mut ItemTossEvent) -> Flow {
        if host.on(MOD_ID) {
            physics::toss(host, event);
        }
        Flow::Continue
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) && host.on(MOD_ID) {
            physics::tick(host);
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        // 开着界面（聊天、背包…）时不吃按键，免得打字打一半把菜单弹出来
        if !host.on(MOD_ID) || !host.playing() || host.mod_screen().is_some() || host.screen_title().is_some() {
            return;
        }
        if hotkey::fires(host, event) {
            menu::open_force(host);
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        render::tick(host);
        if !host.on(MOD_ID) {
            return;
        }
        menu::tick(host);
        if host.playing() && hotkey::fixed(host).is_none() && host.consume_click(MOD_ID, "menu") {
            menu::open(host);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.on(MOD_ID) {
            menu::screen_render(host, event);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        menu::screen_press(host, event)
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        menu::screen_drag(host, event)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        menu::screen_release(host, event)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        menu::screen_scroll(host, event)
    }

    fn touch_input(&self, host: &mut dyn ClientHost, event: &mut TouchInputEvent) -> Flow {
        menu::touch(host, event)
    }
}

