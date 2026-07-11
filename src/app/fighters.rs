//! Selectable fighter roster: art, combat kit, unique supers, voice lines.

use bevy::prelude::*;
use std::collections::HashSet;

use crate::app::resources::HitFxStyle;
use crate::core::Side;

/// One playable / AI character entry.
#[derive(Debug, Clone, Copy)]
pub struct FighterDef {
    pub id: usize,
    pub name: &'static str,
    pub short: &'static str,
    pub title: &'static str,
    pub folder: &'static str,
    pub tint: Color,
    pub card: Color,
    /// Light / mid attack name (shown in feedback).
    pub move_light: &'static str,
    /// Heavy / weak-point attack name.
    pub move_heavy: &'static str,
    /// Super skill name (shouted + HUD).
    pub super_name: &'static str,
    /// One-line super description for kids.
    pub super_desc: &'static str,
    pub super_kind: SuperKind,
    pub super_dmg: i32,
    /// Preferred impact VFX layout.
    pub hit_style: HitFxStyle,
    /// Color palette index for hit sparks (0..7).
    pub palette: u8,
    /// Voice when locked in select / enter battle.
    pub voice_select: &'static str,
    /// Voice when super lands (skill name shout).
    pub voice_super: &'static str,
    /// Voice on win.
    pub voice_win: &'static str,
}

/// How the body moves during a super (projectiles can fly without a dash).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuperMotionStyle {
    /// Stay home, cast, projectiles fly to foe.
    Cast,
    /// Jump / dash into the opponent.
    Rush,
    /// Big stomp in place (earth).
    Slam,
    /// Teleport-style shadow steps.
    Blink,
}

impl SuperKind {
    pub fn motion_style(self) -> SuperMotionStyle {
        match self {
            // Body does not need to run across — pure projectile / area supers.
            SuperKind::GiftRain
            | SuperKind::SnowBomb
            | SuperKind::Inferno
            | SuperKind::ThunderGrid
            | SuperKind::CherryStorm
            | SuperKind::LeafDance
            | SuperKind::FrostLance
            | SuperKind::ArcaneOrb
            | SuperKind::GoldBurst
            | SuperKind::DarkWave
            | SuperKind::BladeStorm => SuperMotionStyle::Cast,
            SuperKind::EarthSmash => SuperMotionStyle::Slam,
            SuperKind::ShadowStep => SuperMotionStyle::Blink,
            SuperKind::FreedomRush | SuperKind::StarKick | SuperKind::PowerLeap => {
                SuperMotionStyle::Rush
            }
        }
    }
}

/// Unique full-screen super presentation kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuperKind {
    /// 银甲 — 剑气横扫
    BladeStorm,
    /// 黑甲 — 暗影冲击
    DarkWave,
    /// 青铜 — 大地震击
    EarthSmash,
    /// 自由骑士 — 冲锋连斩
    FreedomRush,
    /// 冒险女孩 — 星光踢
    StarKick,
    /// 平台英雄 — 超级跳跃砸
    PowerLeap,
    /// 圣诞 — 礼物雨
    GiftRain,
    /// 黄金 — 金币爆发
    GoldBurst,
    /// 翡翠 — 绿叶乱舞
    LeafDance,
    /// 星紫 — 魔法星环
    ArcaneOrb,
    /// 冰蓝 — 冰锥风暴
    FrostLance,
    /// 火焰 — 烈焰龙卷
    Inferno,
    /// 粉樱 — 花瓣风暴
    CherryStorm,
    /// 雷电 — 闪电网
    ThunderGrid,
    /// 暗夜 — 影分身斩
    ShadowStep,
    /// 雪人 — 雪球轰炸
    SnowBomb,
}

/// 4×4 arcade roster (16 fighters).
pub fn roster() -> &'static [FighterDef] {
    const LIST: &[FighterDef] = &[
        FighterDef {
            id: 0,
            name: "银甲骑士",
            short: "银甲",
            title: "正派主角",
            folder: "sprites/silver",
            tint: Color::WHITE,
            card: Color::srgb(0.55, 0.7, 0.95),
            move_light: "银光斩",
            move_heavy: "破甲突刺",
            super_name: "圣剑风暴",
            super_desc: "无数剑气横扫全场！",
            super_kind: SuperKind::BladeStorm,
            super_dmg: 48,
            hit_style: HitFxStyle::Slash,
            palette: 6,
            voice_select: "银甲骑士，参战！",
            voice_super: "圣剑风暴！",
            voice_win: "正义必胜！",
        },
        FighterDef {
            id: 1,
            name: "黑甲骑士",
            short: "黑甲",
            title: "酷酷守护",
            folder: "sprites/black",
            tint: Color::WHITE,
            card: Color::srgb(0.4, 0.4, 0.5),
            move_light: "暗影拳",
            move_heavy: "重铠撞击",
            super_name: "暗影冲击",
            super_desc: "黑影巨浪吞没对手！",
            super_kind: SuperKind::DarkWave,
            super_dmg: 50,
            hit_style: HitFxStyle::ShockRing,
            palette: 4,
            voice_select: "黑甲骑士，登场。",
            voice_super: "暗影冲击！",
            voice_win: "阴影结束了。",
        },
        FighterDef {
            id: 2,
            name: "青铜骑士",
            short: "青铜",
            title: "沉稳有力",
            folder: "sprites/bronze",
            tint: Color::WHITE,
            card: Color::srgb(0.9, 0.55, 0.25),
            move_light: "铜锤",
            move_heavy: "裂地砸",
            super_name: "大地震击",
            super_desc: "地面碎裂，巨石飞溅！",
            super_kind: SuperKind::EarthSmash,
            super_dmg: 52,
            hit_style: HitFxStyle::Pillar,
            palette: 3,
            voice_select: "青铜骑士，准备就绪！",
            voice_super: "大地震击！",
            voice_win: "稳如泰山！",
        },
        FighterDef {
            id: 3,
            name: "自由骑士",
            short: "自由",
            title: "冒险之星",
            folder: "sprites/free_knight",
            tint: Color::WHITE,
            card: Color::srgb(0.35, 0.6, 1.0),
            move_light: "疾风斩",
            move_heavy: "回旋踢",
            super_name: "自由冲锋",
            super_desc: "高速冲刺连斩！",
            super_kind: SuperKind::FreedomRush,
            super_dmg: 46,
            hit_style: HitFxStyle::CrossBurst,
            palette: 2,
            voice_select: "自由骑士，出发！",
            voice_super: "自由冲锋！",
            voice_win: "冒险永不结束！",
        },
        FighterDef {
            id: 4,
            name: "冒险之星",
            short: "冒险",
            title: "勇敢闯关",
            folder: "sprites/hero",
            tint: Color::srgb(1.0, 0.78, 0.9),
            card: Color::srgb(1.0, 0.55, 0.75),
            move_light: "连环踢",
            move_heavy: "旋风腿",
            super_name: "星光飞踢",
            super_desc: "闪亮星星踢向对手！",
            super_kind: SuperKind::StarKick,
            super_dmg: 45,
            hit_style: HitFxStyle::Star,
            palette: 4,
            voice_select: "冒险之星，加油！",
            voice_super: "星光飞踢！",
            voice_win: "我们做到了！",
        },
        FighterDef {
            id: 5,
            name: "平台英雄",
            short: "英雄",
            title: "经典闯关",
            folder: "sprites/hero",
            tint: Color::WHITE,
            card: Color::srgb(0.3, 0.85, 0.55),
            move_light: "滑铲",
            move_heavy: "腾空砸",
            super_name: "超级跃击",
            super_desc: "高高跳起再砸落！",
            super_kind: SuperKind::PowerLeap,
            super_dmg: 47,
            hit_style: HitFxStyle::Pillar,
            palette: 5,
            voice_select: "英雄登场！",
            voice_super: "超级跃击！",
            voice_win: "过关！",
        },
        FighterDef {
            id: 6,
            name: "圣诞勇士",
            short: "圣诞",
            title: "快乐礼物",
            folder: "sprites/santa",
            tint: Color::WHITE,
            card: Color::srgb(0.95, 0.25, 0.25),
            move_light: "礼物砸",
            move_heavy: "铃铛震",
            super_name: "圣诞礼物雨",
            super_desc: "全屏礼物从天而降！",
            super_kind: SuperKind::GiftRain,
            super_dmg: 50,
            hit_style: HitFxStyle::Scatter,
            palette: 3,
            voice_select: "呵呵，圣诞快乐！",
            voice_super: "圣诞礼物雨！",
            voice_win: "明年见！",
        },
        FighterDef {
            id: 7,
            name: "黄金剑士",
            short: "黄金",
            title: "闪亮一击",
            folder: "sprites/free_knight",
            tint: Color::srgb(1.0, 0.88, 0.35),
            card: Color::srgb(1.0, 0.8, 0.15),
            move_light: "金光斩",
            move_heavy: "富贵一击",
            super_name: "黄金爆发",
            super_desc: "金币与金光炸裂全场！",
            super_kind: SuperKind::GoldBurst,
            super_dmg: 49,
            hit_style: HitFxStyle::Star,
            palette: 0,
            voice_select: "黄金剑士，闪耀！",
            voice_super: "黄金爆发！",
            voice_win: "金光万丈！",
        },
        FighterDef {
            id: 8,
            name: "翡翠游侠",
            short: "翡翠",
            title: "敏捷灵巧",
            folder: "sprites/bronze",
            tint: Color::srgb(0.55, 1.0, 0.65),
            card: Color::srgb(0.2, 0.8, 0.4),
            move_light: "藤鞭",
            move_heavy: "叶刃",
            super_name: "绿叶乱舞",
            super_desc: "叶片如刀旋舞！",
            super_kind: SuperKind::LeafDance,
            super_dmg: 44,
            hit_style: HitFxStyle::Scatter,
            palette: 5,
            voice_select: "翡翠游侠，守护森林！",
            voice_super: "绿叶乱舞！",
            voice_win: "自然的胜利！",
        },
        FighterDef {
            id: 9,
            name: "星紫法骑",
            short: "星紫",
            title: "神秘魔法",
            folder: "sprites/black",
            tint: Color::srgb(0.85, 0.65, 1.0),
            card: Color::srgb(0.7, 0.35, 0.95),
            move_light: "魔弹",
            move_heavy: "星爆",
            super_name: "奥术星环",
            super_desc: "紫色魔法星环爆炸！",
            super_kind: SuperKind::ArcaneOrb,
            super_dmg: 51,
            hit_style: HitFxStyle::ShockRing,
            palette: 1,
            voice_select: "星紫法骑，咏唱准备。",
            voice_super: "奥术星环！",
            voice_win: "魔法无敌！",
        },
        FighterDef {
            id: 10,
            name: "冰蓝卫士",
            short: "冰蓝",
            title: "冷静防御",
            folder: "sprites/silver",
            tint: Color::srgb(0.7, 0.95, 1.0),
            card: Color::srgb(0.35, 0.85, 1.0),
            move_light: "冰刺",
            move_heavy: "寒冰盾击",
            super_name: "冰锥风暴",
            super_desc: "冰锥从四面八方袭来！",
            super_kind: SuperKind::FrostLance,
            super_dmg: 47,
            hit_style: HitFxStyle::Slash,
            palette: 2,
            voice_select: "冰蓝卫士，冻结一切。",
            voice_super: "冰锥风暴！",
            voice_win: "冷静收场。",
        },
        FighterDef {
            id: 11,
            name: "火焰武士",
            short: "火焰",
            title: "热血连击",
            folder: "sprites/free_knight",
            tint: Color::srgb(1.0, 0.45, 0.25),
            card: Color::srgb(1.0, 0.4, 0.15),
            move_light: "火拳",
            move_heavy: "爆炎斩",
            super_name: "烈焰龙卷",
            super_desc: "火焰龙卷席卷战场！",
            super_kind: SuperKind::Inferno,
            super_dmg: 53,
            hit_style: HitFxStyle::Pillar,
            palette: 3,
            voice_select: "火焰武士，燃烧吧！",
            voice_super: "烈焰龙卷！",
            voice_win: "灰烬！",
        },
        FighterDef {
            id: 12,
            name: "粉樱剑士",
            short: "粉樱",
            title: "柔中带刚",
            folder: "sprites/free_knight",
            tint: Color::srgb(1.0, 0.75, 0.9),
            card: Color::srgb(1.0, 0.5, 0.75),
            move_light: "花拳",
            move_heavy: "樱舞踢",
            super_name: "花瓣风暴",
            super_desc: "粉色花瓣铺天盖地！",
            super_kind: SuperKind::CherryStorm,
            super_dmg: 45,
            hit_style: HitFxStyle::Scatter,
            palette: 4,
            voice_select: "粉樱剑士，请多指教！",
            voice_super: "花瓣风暴！",
            voice_win: "樱花飘落～",
        },
        FighterDef {
            id: 13,
            name: "雷电英雄",
            short: "雷电",
            title: "霹雳一闪",
            folder: "sprites/hero",
            tint: Color::srgb(0.65, 0.9, 1.0),
            card: Color::srgb(0.45, 0.8, 1.0),
            move_light: "电光拳",
            move_heavy: "雷鸣踢",
            super_name: "闪电天网",
            super_desc: "闪电织成大网！",
            super_kind: SuperKind::ThunderGrid,
            super_dmg: 52,
            hit_style: HitFxStyle::Star,
            palette: 2,
            voice_select: "雷电英雄，充电完毕！",
            voice_super: "闪电天网！",
            voice_win: "满电胜利！",
        },
        FighterDef {
            id: 14,
            name: "暗夜刺客",
            short: "暗夜",
            title: "悄无无声",
            folder: "sprites/black",
            tint: Color::srgb(0.55, 0.55, 0.75),
            card: Color::srgb(0.3, 0.3, 0.55),
            move_light: "影刺",
            move_heavy: "背刺",
            super_name: "影分身斩",
            super_desc: "影子分身四面围攻！",
            super_kind: SuperKind::ShadowStep,
            super_dmg: 50,
            hit_style: HitFxStyle::Slash,
            palette: 1,
            voice_select: "……暗夜刺客。",
            voice_super: "影分身斩！",
            voice_win: "任务完成。",
        },
        FighterDef {
            id: 15,
            name: "雪人战将",
            short: "雪人",
            title: "冰雪派对",
            folder: "sprites/santa",
            tint: Color::srgb(0.85, 0.95, 1.0),
            card: Color::srgb(0.7, 0.9, 1.0),
            move_light: "雪球",
            move_heavy: "滚雪堆",
            super_name: "雪球轰炸",
            super_desc: "巨型雪球从天砸下！",
            super_kind: SuperKind::SnowBomb,
            super_dmg: 48,
            hit_style: HitFxStyle::Scatter,
            palette: 6,
            voice_select: "雪人战将，嗨！",
            voice_super: "雪球轰炸！",
            voice_win: "堆雪人庆祝！",
        },
    ];
    LIST
}

/// Arcade grid columns (KOF-style).
pub const GRID_COLS: usize = 4;

pub fn fighter_count() -> usize {
    roster().len()
}

pub fn fighter_at(index: usize) -> &'static FighterDef {
    let list = roster();
    let normalized = index % list.len();
    debug_assert_eq!(
        list[normalized].id, normalized,
        "fighter id must match roster index"
    );
    &list[normalized]
}

pub fn fighter_for_side(session_p1: usize, session_p2: usize, side: Side) -> &'static FighterDef {
    match side {
        Side::P1 => fighter_at(session_p1),
        Side::P2 => fighter_at(session_p2),
    }
}

/// Unique sprite folders needed by the roster (for asset loading).
pub fn unique_folders() -> Vec<&'static str> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for f in roster() {
        if seen.insert(f.folder) {
            out.push(f.folder);
        }
    }
    out
}

pub fn anim_slot(folder: &str) -> usize {
    unique_folders()
        .iter()
        .position(|f| *f == folder)
        .unwrap_or(0)
}

pub fn grid_rows() -> usize {
    let n = fighter_count();
    n.div_ceil(GRID_COLS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_ids_and_animation_assets_are_complete() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for (index, fighter) in roster().iter().enumerate() {
            assert_eq!(fighter.id, index, "roster id mismatch for {}", fighter.name);
            for (prefix, count) in [
                ("idle", 4),
                ("walk", 4),
                ("attack", 4),
                ("hurt", 4),
                ("jump", 3),
                ("dead", 6),
            ] {
                for frame in 1..=count {
                    let path = root
                        .join(fighter.folder)
                        .join(format!("{prefix}_{frame}.png"));
                    assert!(path.is_file(), "missing fighter asset: {}", path.display());
                }
            }
        }
    }
}
