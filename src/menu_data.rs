//! ItemPhysic Lite 的设置表。

use crate::menu::{Def, Kind, Row, Section};

pub const MOD_ID: &str = "itemphysic";
pub const TITLE: &str = "物品物理掉落";

const T: Kind = Kind::Toggle;
const fn r(min: f64, max: f64, step: f64) -> Kind {
    Kind::Range { min, max, step }
}

pub const ROWS: &[Row] = &[
    Row { key: "menukey", name: "菜单按键", kind: Kind::Key, def: Def::Choice(0) },
    Row { key: "enabled", name: "启用物品物理", kind: T, def: Def::Bool(true) },
    Row { key: "stable", name: "稳定模式（关闭额外物理）", kind: T, def: Def::Bool(true) },
    Row { key: "customthrow", name: "按视角方向抛出", kind: T, def: Def::Bool(false) },
    Row { key: "power", name: "投掷力度", kind: r(0.05, 1.2, 0.05), def: Def::Num(0.35) },
    Row { key: "lift", name: "抛出上抬", kind: r(0.0, 0.4, 0.02), def: Def::Num(0.12) },
    Row { key: "bounce", name: "落地弹跳", kind: T, def: Def::Bool(false) },
    Row { key: "bouncepower", name: "弹跳力度", kind: r(0.0, 0.6, 0.05), def: Def::Num(0.22) },
    Row { key: "friction", name: "摩擦/空气阻力", kind: r(0.0, 0.9, 0.05), def: Def::Num(0.0) },
];

pub const SECTIONS: &[Section] = &[
    Section { name: "按键", start: 0, len: 1 },
    Section { name: "模式", start: 1, len: 2 },
    Section { name: "实验投掷（关闭稳定模式后生效）", start: 3, len: 3 },
    Section { name: "实验落地（关闭稳定模式后生效）", start: 6, len: 3 },
];

