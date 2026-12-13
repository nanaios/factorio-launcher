//! Factorio 2.x の GUI の質感を、本体の画像を使わずに描く。
//!
//! Factorio の GUI の部品は 9 スライスの画像でできていて、辺に「明るい縁 → 中央」「暗い縁 → 中央」の
//! なめらかな陰影があり、周りにぼんやりした影や光が付く。ここではそれを
//!
//! - 面: 中央の色と、四辺それぞれの「辺からの距離に対する色の変化」（[`Stops`]）
//! - 影・光: 辺から離れるほど薄くなる半透明の帯
//!
//! で表し、頂点に色を持たせたメッシュで描く。距離の単位は egui のポイント
//! （Factorio の GUI 倍率 100% のときのピクセルに当たる）。
//! 色の値は Factorio 2.1 の画面に寄せて選んだもの。

use eframe::egui::{Color32, Mesh, Pos2, Rect, Shape, Vec2, epaint::RectShape, pos2, vec2};

use crate::theme::color;

/// 辺からの距離と、その位置の色。距離の小さい順に並べる。最後の距離が陰影の幅になる。
pub type Stops<'a> = &'a [(f32, Color32)];

/// 面の見た目。
#[derive(Clone, Copy, Debug)]
pub struct Face<'a> {
    pub center: Color32,
    pub top: Stops<'a>,
    pub bottom: Stops<'a>,
    /// 左右と、斜めの辺（矢印の先）
    pub side: Stops<'a>,
}

impl<'a> Face<'a> {
    /// 外向きの法線から、その辺の陰影を選ぶ。
    fn stops_for(&self, normal: Vec2) -> Stops<'a> {
        if normal.y < -0.75 {
            self.top
        } else if normal.y > 0.75 {
            self.bottom
        } else {
            self.side
        }
    }
}

/// ボタンの状態ごとの面と、ホバーしたときに周りに出る光の色。
#[derive(Debug)]
pub struct ButtonSkin {
    pub normal: Face<'static>,
    pub hovered: Face<'static>,
    pub pressed: Face<'static>,
    pub disabled: Face<'static>,
    pub glow: Color32,
}

/// くぼんだパネルを置く場所の地。くぼみの縁の色が変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    /// ウィンドウの地（[`color::FRAME`]）
    Frame,
    /// 浅いパネルの地（[`color::SHALLOW`]）
    Shallow,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn black(alpha: u8) -> Color32 {
    Color32::from_black_alpha(alpha)
}

// ---------------------------------------------------------------------------
// 影と光

/// 部品の周りの、茶色がかった薄い影（Factorio の「dirt」）。
pub const DIRT: Color32 = Color32::from_rgba_premultiplied(4, 2, 1, 70);
/// ウィンドウやダイアログの周りの影。
pub const FRAME_SHADOW: Color32 = black(61);
/// 影や光の広がる幅。
pub const GLOW_WIDTH: f32 = 4.0;

/// くぼみの内側の縁に沿った影。
const INNER_SHADOW: Stops = &[
    (0.0, black(176)),
    (1.0, black(107)),
    (2.0, black(46)),
    (3.0, black(8)),
    (4.0, Color32::TRANSPARENT),
];

// ---------------------------------------------------------------------------
// ボタン

/// 灰色の通常のボタン。ホバーでオレンジになり、押すと明るいオレンジに沈む。
pub const GRAY_BUTTON: ButtonSkin = ButtonSkin {
    normal: Face {
        center: rgb(0x8e8e8e),
        top: &[
            (0.0, rgb(0xc9c9c9)),
            (1.0, rgb(0xa9a9a9)),
            (2.0, rgb(0x8a8a8a)),
            (3.0, rgb(0x8e8e8e)),
        ],
        bottom: &[
            (0.0, rgb(0x0a0a0a)),
            (0.9, rgb(0x0a0a0a)),
            (1.25, rgb(0x323232)),
            (1.75, rgb(0x6a6a6a)),
            (2.5, rgb(0x8b8b8b)),
        ],
        side: &[
            (0.0, rgb(0x5f5f5f)),
            (1.0, rgb(0x797979)),
            (2.0, rgb(0x898989)),
            (3.0, rgb(0x8e8e8e)),
        ],
    },
    hovered: ORANGE_HOVERED,
    pressed: ORANGE_PRESSED,
    disabled: Face {
        center: rgb(0x3a3a3a),
        top: &[
            (0.0, rgb(0x090909)),
            (1.0, rgb(0x121010)),
            (2.0, rgb(0x2d2d2d)),
            (3.0, rgb(0x383838)),
        ],
        bottom: &[
            (0.0, rgb(0x3c3a3a)),
            (0.5, rgb(0x33312e)),
            (1.0, rgb(0x282524)),
            (2.0, rgb(0x2d2d2d)),
            (3.0, rgb(0x383838)),
        ],
        side: &[
            (0.0, rgb(0x090707)),
            (1.0, rgb(0x171717)),
            (2.0, rgb(0x2d2d2d)),
            (3.0, rgb(0x383838)),
        ],
    },
    glow: Color32::from_rgba_premultiplied(152, 120, 72, 176),
};

/// ホバーしたボタン・リスト項目のオレンジ。
const ORANGE_HOVERED: Face<'static> = Face {
    center: rgb(0xe79c26),
    top: &[
        (0.0, rgb(0xf7cb80)),
        (1.0, rgb(0xf6bf65)),
        (2.0, rgb(0xefa633)),
        (3.0, rgb(0xea9f2a)),
    ],
    bottom: &[
        (0.0, rgb(0x411f00)),
        (0.9, rgb(0x411f00)),
        (1.25, rgb(0x7f500d)),
        (1.75, rgb(0xcd8d2a)),
        (2.5, rgb(0xeca22e)),
    ],
    side: &[
        (0.0, rgb(0xcf9132)),
        (1.0, rgb(0xeca638)),
        (2.0, rgb(0xefa633)),
        (3.0, rgb(0xea9f2a)),
    ],
};

/// 押しているボタン・選んでいるリスト項目の、沈んだ明るいオレンジ。
const ORANGE_PRESSED: Face<'static> = Face {
    center: rgb(0xf1bf64),
    top: &[
        (0.0, rgb(0x200c00)),
        (1.0, rgb(0x452e0d)),
        (2.0, rgb(0x966f2e)),
        (3.0, rgb(0xe8b65f)),
        (3.5, rgb(0xf0be64)),
    ],
    bottom: &[
        (0.0, rgb(0x2e281e)),
        (0.5, rgb(0x8a7d69)),
        (1.5, rgb(0xb8a37e)),
        (3.0, rgb(0xe4b45f)),
        (3.5, rgb(0xf0be64)),
    ],
    side: &[
        (0.0, rgb(0x553607)),
        (1.0, rgb(0x946820)),
        (2.0, rgb(0xc89643)),
        (3.0, rgb(0xe8b65f)),
        (3.5, rgb(0xf0be64)),
    ],
};

/// 緑の決定ボタン。
pub const GREEN_BUTTON: ButtonSkin = ButtonSkin {
    normal: Face {
        center: rgb(0x5eb763),
        top: &[
            (0.0, rgb(0x8bd790)),
            (1.0, rgb(0x6fbb75)),
            (2.0, rgb(0x52a457)),
            (3.0, rgb(0x5cb461)),
        ],
        bottom: &[
            (0.0, rgb(0x021803)),
            (0.9, rgb(0x021803)),
            (1.25, rgb(0x143f18)),
            (1.75, rgb(0x3a7c3e)),
            (2.5, rgb(0x55a95a)),
        ],
        side: &[
            (0.0, rgb(0x275c29)),
            (1.0, rgb(0x3c8140)),
            (2.0, rgb(0x52a457)),
            (3.0, rgb(0x5cb461)),
        ],
    },
    hovered: Face {
        center: rgb(0x93e998),
        top: &[
            (0.0, rgb(0xa1fca7)),
            (1.0, rgb(0x89f890)),
            (2.0, rgb(0x7ded83)),
            (3.0, rgb(0x8fea95)),
        ],
        bottom: &[
            (0.0, rgb(0x090909)),
            (0.9, rgb(0x090909)),
            (1.25, rgb(0x245b28)),
            (1.75, rgb(0x57be5e)),
            (2.5, rgb(0x80ec86)),
        ],
        side: &[
            (0.0, rgb(0x31bf3a)),
            (1.0, rgb(0x54e55e)),
            (2.0, rgb(0x7ded83)),
            (3.0, rgb(0x8fea95)),
        ],
    },
    pressed: Face {
        center: rgb(0xd0e094),
        top: &[
            (0.0, rgb(0x051400)),
            (1.0, rgb(0x000701)),
            (1.5, rgb(0x293919)),
            (2.0, rgb(0x637642)),
            (3.0, rgb(0xc9d88d)),
            (3.5, rgb(0xcfde93)),
        ],
        bottom: &[
            (0.0, rgb(0x21311b)),
            (0.5, rgb(0x729063)),
            (1.5, rgb(0xa9c789)),
            (3.0, rgb(0xc9d88d)),
            (3.5, rgb(0xcfde93)),
        ],
        side: &[
            (0.0, rgb(0x40511c)),
            (1.0, rgb(0x7b934a)),
            (2.0, rgb(0xabc073)),
            (3.0, rgb(0xc9d88d)),
            (3.5, rgb(0xcfde93)),
        ],
    },
    disabled: Face {
        center: rgb(0x002500),
        top: &[
            (0.0, rgb(0x17100d)),
            (1.0, rgb(0x000600)),
            (2.0, rgb(0x001701)),
            (3.0, rgb(0x002500)),
        ],
        bottom: &[
            (0.0, rgb(0x0c1203)),
            (0.5, rgb(0x062e03)),
            (1.0, rgb(0x003301)),
            (2.0, rgb(0x003000)),
            (3.0, rgb(0x002500)),
        ],
        side: &[
            (0.0, rgb(0x031303)),
            (2.0, rgb(0x002101)),
            (3.0, rgb(0x002500)),
        ],
    },
    glow: Color32::from_rgba_premultiplied(47, 74, 48, 88),
};

/// 赤の戻る・削除ボタン。
pub const RED_BUTTON: ButtonSkin = ButtonSkin {
    normal: Face {
        center: rgb(0xfe5a5a),
        top: &[
            (0.0, rgb(0xfb8383)),
            (1.0, rgb(0xfa6969)),
            (2.0, rgb(0xfb4d4d)),
            (3.0, rgb(0xfd5757)),
        ],
        bottom: &[
            (0.0, rgb(0x090909)),
            (0.9, rgb(0x090909)),
            (1.25, rgb(0x5c1919)),
            (1.75, rgb(0xc63737)),
            (2.5, rgb(0xfc5050)),
        ],
        side: &[
            (0.0, rgb(0xbc2323)),
            (1.0, rgb(0xe93737)),
            (2.0, rgb(0xfb4d4d)),
            (3.0, rgb(0xfd5757)),
        ],
    },
    hovered: Face {
        center: rgb(0xff9c9c),
        top: &[
            (0.0, rgb(0xfea2a2)),
            (1.0, rgb(0xfe9494)),
            (2.0, rgb(0xff8e8e)),
            (3.0, rgb(0xff9a9a)),
        ],
        bottom: &[
            (0.0, rgb(0x090909)),
            (0.9, rgb(0x090909)),
            (1.25, rgb(0x5f3030)),
            (1.75, rgb(0xca6a6a)),
            (2.5, rgb(0xff9090)),
        ],
        side: &[
            (0.0, rgb(0xc45252)),
            (1.0, rgb(0xef7373)),
            (2.0, rgb(0xff8e8e)),
            (3.0, rgb(0xff9a9a)),
        ],
    },
    pressed: Face {
        center: rgb(0xfca9a9),
        top: &[
            (0.0, rgb(0x362121)),
            (0.5, rgb(0x291212)),
            (1.0, rgb(0x511a1a)),
            (1.5, rgb(0xa95151)),
            (2.0, rgb(0xde7e7e)),
            (3.0, rgb(0xf39f9f)),
            (3.5, rgb(0xf9a7a7)),
        ],
        bottom: &[
            (0.0, rgb(0x311a1a)),
            (0.5, rgb(0x955353)),
            (1.0, rgb(0xc06565)),
            (2.0, rgb(0xde7e7e)),
            (3.0, rgb(0xf39f9f)),
            (3.5, rgb(0xf9a7a7)),
        ],
        side: &[
            (0.0, rgb(0x651b1b)),
            (1.0, rgb(0xb34646)),
            (2.0, rgb(0xde7e7e)),
            (3.0, rgb(0xf39f9f)),
            (3.5, rgb(0xf9a7a7)),
        ],
    },
    disabled: Face {
        center: rgb(0x561919),
        top: &[
            (0.0, rgb(0x362121)),
            (0.5, rgb(0x291212)),
            (1.0, rgb(0x170303)),
            (2.0, rgb(0x370d0d)),
            (3.0, rgb(0x501717)),
        ],
        bottom: &[
            (0.0, rgb(0x271717)),
            (0.5, rgb(0x674242)),
            (1.0, rgb(0x673e3e)),
            (1.5, rgb(0x452020)),
            (2.0, rgb(0x370d0d)),
            (3.0, rgb(0x501717)),
        ],
        side: &[
            (0.0, rgb(0x0b0303)),
            (1.0, rgb(0x130202)),
            (2.0, rgb(0x370d0d)),
            (3.0, rgb(0x501717)),
        ],
    },
    glow: Color32::from_rgba_premultiplied(88, 31, 31, 88),
};

// ---------------------------------------------------------------------------
// リスト項目

/// リストの項目。暗い地で、上端にだけ細い明るい線がある。ホバーと選択は [`GRAY_BUTTON`] のオレンジ。
pub const LIST_ITEM: Face<'static> = Face {
    center: color::DEEP,
    top: &[
        (0.0, rgb(0x413f41)),
        (0.5, rgb(0x282528)),
        (1.0, rgb(0x121112)),
        (2.0, rgb(0x1a191a)),
        (3.0, rgb(0x1e1c1e)),
    ],
    bottom: &[
        (0.0, rgb(0x030203)),
        (0.5, rgb(0x090709)),
        (1.0, rgb(0x121112)),
        (2.0, rgb(0x1a191a)),
        (3.0, rgb(0x1e1c1e)),
    ],
    side: &[
        (0.0, rgb(0x0a090a)),
        (1.0, rgb(0x121112)),
        (2.0, rgb(0x1a191a)),
        (3.0, rgb(0x1e1c1e)),
    ],
};

/// 選んでいるリスト項目。
pub const LIST_ITEM_SELECTED: Face<'static> = ORANGE_PRESSED;

/// 選んでいるリスト項目にホバーしたとき。上端が暗く、下端が明るい（押し込んだオレンジ）。
pub const LIST_ITEM_SELECTED_HOVERED: Face<'static> = Face {
    center: rgb(0xe79d27),
    top: &[
        (0.0, rgb(0x411f00)),
        (0.9, rgb(0x411f00)),
        (1.25, rgb(0x7f500d)),
        (1.75, rgb(0xcd8d2b)),
        (2.5, rgb(0xeea430)),
    ],
    bottom: &[
        (0.0, rgb(0xefca91)),
        (1.0, rgb(0xf7bf65)),
        (2.0, rgb(0xf0a734)),
        (3.0, rgb(0xeba12c)),
    ],
    side: &[
        (0.0, rgb(0xb47b24)),
        (1.0, rgb(0xeda639)),
        (2.0, rgb(0xf0a734)),
        (3.0, rgb(0xeba12c)),
    ],
};

/// ホバーしたリスト項目。
pub const LIST_ITEM_HOVERED: Face<'static> = ORANGE_HOVERED;

// ---------------------------------------------------------------------------
// タブ

/// 選んでいないタブ。灰色で、下に行くほど暗い。
pub const TAB: Face<'static> = Face {
    center: rgb(0x8f8f8f),
    top: &[
        (0.0, rgb(0xe0e0e0)),
        (1.0, rgb(0xbdbdbd)),
        (2.0, rgb(0x8a8a8a)),
        (3.0, rgb(0x8e8e8e)),
    ],
    bottom: &[
        (0.0, rgb(0x4f4f4f)),
        (1.0, rgb(0x6d6d6d)),
        (2.0, rgb(0x828282)),
        (3.0, rgb(0x8d8d8d)),
        (4.0, rgb(0x8f8f8f)),
    ],
    side: &[
        (0.0, rgb(0x5f5f5f)),
        (1.0, rgb(0x797979)),
        (2.0, rgb(0x898989)),
        (3.0, rgb(0x8e8e8e)),
    ],
};

/// 選んでいるタブ。下の面と同じ色で、下の辺はなく面とつながる。
pub const TAB_SELECTED: Face<'static> = Face {
    center: color::SHALLOW,
    top: &[
        (0.0, rgb(0x6a6867)),
        (1.0, rgb(0x575453)),
        (2.0, rgb(0x3c3838)),
        (3.0, rgb(0x3e3c3d)),
    ],
    bottom: &[],
    side: &[
        (0.0, rgb(0x2b2320)),
        (1.0, rgb(0x36302e)),
        (2.0, rgb(0x3c3838)),
        (3.0, color::SHALLOW),
    ],
};

/// ホバーしたタブ。
pub const TAB_HOVERED: Face<'static> = Face {
    center: rgb(0xe69b24),
    top: &[
        (0.0, rgb(0xf7cb80)),
        (1.0, rgb(0xf7c067)),
        (2.0, rgb(0xf1a836)),
        (3.0, rgb(0xeca22d)),
    ],
    bottom: &[
        (0.0, rgb(0x815510)),
        (1.0, rgb(0xb07719)),
        (2.0, rgb(0xd08d20)),
        (3.0, rgb(0xe29923)),
        (4.0, rgb(0xe69b24)),
    ],
    side: &[
        (0.0, rgb(0xcf9132)),
        (1.0, rgb(0xeca638)),
        (2.0, rgb(0xefa633)),
        (3.0, rgb(0xea9f2a)),
    ],
};

/// 押しているタブ。
pub const TAB_PRESSED: Face<'static> = Face {
    center: rgb(0xf1bf64),
    top: &[
        (0.0, rgb(0xe7d8c2)),
        (1.0, rgb(0xe6cfac)),
        (2.0, rgb(0xe9c487)),
        (3.0, rgb(0xefbc63)),
    ],
    bottom: &[
        (0.0, rgb(0x886b35)),
        (1.0, rgb(0xb9924b)),
        (2.0, rgb(0xdbad5b)),
        (3.0, rgb(0xeebc62)),
        (4.0, rgb(0xf1bf64)),
    ],
    side: &[
        (0.0, rgb(0xba7e20)),
        (1.0, rgb(0xcf9130)),
        (2.0, rgb(0xe6ad4e)),
        (3.0, rgb(0xefbc63)),
    ],
};

/// タブの下の面。左右の辺はなく、上は明るく、下は暗い。
const TAB_PANE: Face<'static> = Face {
    center: color::SHALLOW,
    top: &[
        (0.0, rgb(0x6a6867)),
        (1.0, rgb(0x575453)),
        (2.0, rgb(0x3c3838)),
        (3.5, color::SHALLOW),
    ],
    bottom: &[
        (0.0, rgb(0x111111)),
        (1.0, rgb(0x111111)),
        (1.5, rgb(0x1f1c1b)),
        (2.0, rgb(0x322e2d)),
        (2.5, rgb(0x3c3838)),
        (3.5, color::SHALLOW),
    ],
    side: &[],
};

// ---------------------------------------------------------------------------
// 入力欄

/// 入力欄。灰色の地で、上の縁が暗くくぼんでいる。
pub const TEXTBOX: Face<'static> = Face {
    center: rgb(0x838383),
    top: &[
        (0.0, rgb(0x070707)),
        (1.0, rgb(0x1e1e1e)),
        (1.5, rgb(0x4a4a4a)),
        (2.0, rgb(0x6b6b6b)),
        (3.0, rgb(0x7f7f7f)),
    ],
    bottom: &[
        (0.0, rgb(0x6f6f6f)),
        (1.5, rgb(0x636363)),
        (2.0, rgb(0x6b6b6b)),
        (3.0, rgb(0x7f7f7f)),
    ],
    side: &[
        (0.0, rgb(0x191919)),
        (1.0, rgb(0x464646)),
        (2.0, rgb(0x6c6c6c)),
        (3.0, rgb(0x7f7f7f)),
    ],
};

/// 入力中の入力欄。明るいクリーム色。
pub const TEXTBOX_ACTIVE: Face<'static> = Face {
    center: rgb(0xf0dbb5),
    top: &[
        (0.0, rgb(0x000000)),
        (0.5, rgb(0x322106)),
        (1.0, rgb(0x917242)),
        (1.5, rgb(0xd2b283)),
        (2.0, rgb(0xf0d5a8)),
        (3.0, rgb(0xf0dab3)),
    ],
    bottom: &[
        (0.0, rgb(0x75624a)),
        (0.5, rgb(0xb7a791)),
        (1.0, rgb(0xf0dec1)),
        (1.5, rgb(0xf0d7af)),
        (2.0, rgb(0xf0d5a8)),
        (3.0, rgb(0xf0dab3)),
    ],
    side: &[
        (0.0, rgb(0xa7895c)),
        (1.0, rgb(0xe9c691)),
        (2.0, rgb(0xf0d6a9)),
        (3.0, rgb(0xf0dab3)),
    ],
};

// ---------------------------------------------------------------------------
// ウィンドウとパネル

/// ウィンドウ・ダイアログの地。上の縁が明るく、左右は茶色がかった暗さ、下の縁は黒い。
pub const FRAME: Face<'static> = Face {
    center: color::FRAME,
    top: &[
        (0.0, rgb(0x646261)),
        (1.0, rgb(0x4e4c4b)),
        (2.0, rgb(0x2c2a2a)),
        (3.0, rgb(0x2d2c2c)),
    ],
    bottom: &[
        (0.0, rgb(0x000000)),
        (1.0, rgb(0x000000)),
        (1.5, rgb(0x060605)),
        (2.0, rgb(0x201c1b)),
        (2.5, rgb(0x2c2a2a)),
        (3.5, color::FRAME),
    ],
    side: &[
        (0.0, rgb(0x1e1512)),
        (1.0, rgb(0x282220)),
        (2.0, rgb(0x2c2a2a)),
        (3.5, color::FRAME),
    ],
};

/// くぼみの縁の幅。中身の外側に描く。
pub const INSET_BORDER: f32 = 4.0;

/// ウィンドウの地に置いたくぼみの縁。上は暗く落ち込み、下は明るい。中央の色はパネルごとに決める。
const INSET_ON_FRAME: Face<'static> = Face {
    center: Color32::TRANSPARENT,
    top: &[
        (0.0, color::FRAME),
        (1.5, rgb(0x2c2a2a)),
        (2.0, rgb(0x201c1b)),
        (2.5, rgb(0x060605)),
        (3.0, rgb(0x000000)),
        (4.0, rgb(0x000000)),
    ],
    bottom: &[
        (0.0, color::FRAME),
        (2.0, rgb(0x2c2a2a)),
        (2.5, rgb(0x393635)),
        (3.0, rgb(0x4e4c4b)),
        (4.0, rgb(0x646261)),
    ],
    side: &[
        (0.0, color::FRAME),
        (2.0, rgb(0x2c2a2a)),
        (3.0, rgb(0x282220)),
        (4.0, rgb(0x1e1512)),
    ],
};

/// 浅いパネルの地に置いたくぼみの縁。
const INSET_ON_SHALLOW: Face<'static> = Face {
    center: Color32::TRANSPARENT,
    top: &[
        (0.0, color::SHALLOW),
        (1.5, rgb(0x3c3838)),
        (2.0, rgb(0x322e2d)),
        (2.5, rgb(0x1f1c1b)),
        (3.0, rgb(0x111111)),
        (4.0, rgb(0x111111)),
    ],
    bottom: &[
        (0.0, color::SHALLOW),
        (2.0, rgb(0x3c3838)),
        (2.5, rgb(0x464242)),
        (3.0, rgb(0x575453)),
        (4.0, rgb(0x6a6867)),
    ],
    side: &[
        (0.0, color::SHALLOW),
        (2.0, rgb(0x3c3838)),
        (3.0, rgb(0x36302e)),
        (4.0, rgb(0x2b2320)),
    ],
};

// ---------------------------------------------------------------------------
// 描画

/// 長方形を時計回りの頂点にする。
pub fn rect_points(rect: Rect) -> [Pos2; 4] {
    [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

/// 長方形の面。
pub fn face(rect: Rect, face: &Face) -> Shape {
    face_polygon(&rect_points(rect), face)
}

/// 凸多角形（画面上で時計回り）の面。
pub fn face_polygon(points: &[Pos2], face: &Face) -> Shape {
    let mut mesh = Mesh::default();
    let inner = add_bands(&mut mesh, points, 1.0, |normal| face.stops_for(normal));
    add_fan(&mut mesh, &inner, face.center);
    Shape::mesh(mesh)
}

/// 長方形の外側に広がる、ぼかした影や光。辺のところで `color`、`width` 離れると透明になる。
pub fn glow(rect: Rect, color: Color32, width: f32) -> Shape {
    RectShape::filled(rect.expand(width / 2.0), 0.0, color)
        .with_blur_width(width)
        .into()
}

/// 凸多角形の外側に広がる影や光（矢印の形のボタン用）。
pub fn glow_polygon(points: &[Pos2], color: Color32, width: f32) -> Shape {
    let stops = [
        (0.0, color),
        (width * 0.4, color.gamma_multiply(0.45)),
        (width, Color32::TRANSPARENT),
    ];
    let mut mesh = Mesh::default();
    add_bands(&mut mesh, points, -1.0, |_| &stops);
    Shape::mesh(mesh)
}

/// くぼんだパネルの地と縁。`content` の外側 [`INSET_BORDER`] に縁を描く。
/// 内側の縁の影は [`inset_shadow`] で、中身を描いたあとに重ねる。
pub fn inset(content: Rect, fill: Color32, backdrop: Backdrop) -> Shape {
    let border = match backdrop {
        Backdrop::Frame => INSET_ON_FRAME,
        Backdrop::Shallow => INSET_ON_SHALLOW,
    };
    face(
        content.expand(INSET_BORDER),
        &Face {
            center: fill,
            ..border
        },
    )
}

/// くぼんだパネルの内側の縁に沿った影。中身の上に重ねて、くぼみを深く見せる。
pub fn inset_shadow(content: Rect) -> Shape {
    let mut mesh = Mesh::default();
    add_bands(&mut mesh, &rect_points(content), 1.0, |_| INNER_SHADOW);
    Shape::mesh(mesh)
}

/// タブの下の面と、その上の辺から上へ落ちる影。
pub fn tab_pane(rect: Rect) -> Shape {
    let shadow = Rect::from_min_max(
        pos2(rect.left(), rect.top() - GLOW_WIDTH),
        pos2(rect.right(), rect.top()),
    );
    let mut mesh = Mesh::default();
    add_quad(
        &mut mesh,
        rect_points(shadow),
        [
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            FRAME_SHADOW,
            FRAME_SHADOW,
        ],
    );
    Shape::Vec(vec![Shape::mesh(mesh), face(rect, &TAB_PANE)])
}

/// タイトルバーなどの、つまんで動かせる場所の縦縞。`pixels_per_point` は縞を画素にそろえるのに使う。
pub fn drag_filler(rect: Rect, pixels_per_point: f32) -> Shape {
    let mut shapes = vec![
        glow(
            rect,
            Color32::from_rgba_premultiplied(2, 1, 0, 39),
            GLOW_WIDTH,
        ),
        Shape::rect_filled(rect, 0.0, rgb(0x363536)),
    ];
    // 2 ポイント幅の暗い縞を 4 ポイントおきに。にじまないよう物理ピクセル単位で数える
    let stripe = (2.0 * pixels_per_point).round().max(1.0) / pixels_per_point;
    let mut x = rect.left();
    while x < rect.right() {
        let right = (x + stripe).min(rect.right());
        shapes.push(Shape::rect_filled(
            Rect::from_x_y_ranges(x..=right, rect.y_range()),
            0.0,
            rgb(0x272627),
        ));
        x += 2.0 * stripe;
    }
    // 上の縁は少し暗く、下の縁は落ち込むように暗くする
    const TOP: Stops = &[(0.0, black(40)), (2.0, Color32::TRANSPARENT)];
    const BOTTOM: Stops = &[
        (0.0, black(110)),
        (1.0, black(60)),
        (2.5, Color32::TRANSPARENT),
    ];
    let mut mesh = Mesh::default();
    add_bands(&mut mesh, &rect_points(rect), 1.0, |normal| {
        if normal.y < -0.75 {
            TOP
        } else if normal.y > 0.75 {
            BOTTOM
        } else {
            &[]
        }
    });
    shapes.push(Shape::mesh(mesh));
    Shape::Vec(shapes)
}

/// 画像の縁に重ねる陰影。[`tinted_face_shape`] と同じく、上を明るく、下と左右を暗くして、出っ張った面に見せる。
pub fn raised_edges(rect: Rect) -> Shape {
    const TOP: Stops = &[
        (0.0, Color32::from_rgba_premultiplied(102, 102, 102, 102)),
        (2.0, Color32::TRANSPARENT),
    ];
    const BOTTOM: Stops = &[
        (0.0, black(230)),
        (0.9, black(230)),
        (1.75, black(64)),
        (2.5, Color32::TRANSPARENT),
    ];
    const SIDE: Stops = &[(0.0, black(89)), (2.0, Color32::TRANSPARENT)];
    let mut mesh = Mesh::default();
    add_bands(&mut mesh, &rect_points(rect), 1.0, |normal| {
        if normal.y < -0.75 {
            TOP
        } else if normal.y > 0.75 {
            BOTTOM
        } else {
            SIDE
        }
    });
    Shape::mesh(mesh)
}

/// 色から面を作る（プロファイルのアイコン用）。上を明るく、下と左右を暗くする。
pub fn tinted_face_shape(rect: Rect, base: Color32) -> Shape {
    let lighten = |t| base.lerp_to_gamma(Color32::WHITE, t);
    let darken = |t| base.lerp_to_gamma(Color32::BLACK, t);
    let top = [(0.0, lighten(0.4)), (1.0, lighten(0.2)), (2.0, base)];
    let bottom = [
        (0.0, darken(0.9)),
        (0.9, darken(0.9)),
        (1.25, darken(0.6)),
        (1.75, darken(0.25)),
        (2.5, base),
    ];
    let side = [(0.0, darken(0.35)), (1.0, darken(0.15)), (2.0, base)];
    face(
        rect,
        &Face {
            center: base,
            top: &top,
            bottom: &bottom,
            side: &side,
        },
    )
}

// ---------------------------------------------------------------------------
// メッシュ

/// 帯を何段に分けて描くか。陰影の幅は数ポイントなので、これで十分なめらかに見える。
const BAND_STEPS: usize = 8;

/// 陰影の幅。
fn band_width(stops: Stops) -> f32 {
    stops.last().map_or(0.0, |&(position, _)| position)
}

/// 辺から `distance` の位置の色。
fn color_at(stops: Stops, distance: f32) -> Color32 {
    let Some(&(mut previous_position, mut previous_color)) = stops.first() else {
        return Color32::TRANSPARENT;
    };
    for &(position, color) in stops {
        if distance <= position {
            if position <= previous_position {
                return color;
            }
            let t = (distance - previous_position) / (position - previous_position);
            return previous_color.lerp_to_gamma(color, t);
        }
        previous_position = position;
        previous_color = color;
    }
    previous_color
}

/// 多角形の各辺に沿って、辺ごとの陰影を帯にして描く。`direction` が 1 なら内側、-1 なら外側へ。
/// 隣の辺との境目は斜めに切る（額縁の角と同じ）。戻り値は帯のいちばん奥の多角形。
fn add_bands<'a>(
    mesh: &mut Mesh,
    points: &[Pos2],
    direction: f32,
    stops_for: impl Fn(Vec2) -> Stops<'a>,
) -> Vec<Pos2> {
    let n = points.len();
    let normals: Vec<Vec2> = (0..n)
        .map(|i| {
            let d = (points[(i + 1) % n] - points[i]).normalized();
            // 時計回りなので、進む向きを左に 90 度回すと外向き
            vec2(d.y, -d.x)
        })
        .collect();
    let stops: Vec<Stops> = normals.iter().map(|&normal| stops_for(normal)).collect();

    let mut outer = points.to_vec();
    for step in 1..=BAND_STEPS {
        let t0 = (step - 1) as f32 / BAND_STEPS as f32;
        let t1 = step as f32 / BAND_STEPS as f32;
        let offsets: Vec<f32> = stops
            .iter()
            .map(|&s| direction * band_width(s) * t1)
            .collect();
        let inner = offset_polygon(points, &normals, &offsets);
        for i in 0..n {
            let width = band_width(stops[i]);
            if width <= 0.0 {
                continue;
            }
            let j = (i + 1) % n;
            let c0 = color_at(stops[i], width * t0);
            let c1 = color_at(stops[i], width * t1);
            add_quad(
                mesh,
                [outer[i], outer[j], inner[j], inner[i]],
                [c0, c0, c1, c1],
            );
        }
        outer = inner;
    }
    outer
}

/// 各辺をその法線の逆向き（内側）へ `offsets` ずつずらした多角形。隣り合う辺の直線の交点を頂点にする。
fn offset_polygon(points: &[Pos2], normals: &[Vec2], offsets: &[f32]) -> Vec<Pos2> {
    let n = points.len();
    let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
    (0..n)
        .map(|i| {
            let previous = (i + n - 1) % n;
            let a = points[i] - normals[previous] * offsets[previous];
            let b = points[i] - normals[i] * offsets[i];
            let da = vec2(-normals[previous].y, normals[previous].x);
            let db = vec2(-normals[i].y, normals[i].x);
            let denominator = cross(da, db);
            if denominator.abs() < 1e-4 {
                return b;
            }
            a + da * (cross(b - a, db) / denominator)
        })
        .collect()
}

fn add_quad(mesh: &mut Mesh, points: [Pos2; 4], colors: [Color32; 4]) {
    let base = mesh.vertices.len() as u32;
    for (point, color) in points.into_iter().zip(colors) {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

fn add_fan(mesh: &mut Mesh, points: &[Pos2], color: Color32) {
    let base = mesh.vertices.len() as u32;
    for &point in points {
        mesh.colored_vertex(point, color);
    }
    for i in 1..points.len().saturating_sub(1) as u32 {
        mesh.add_triangle(base, base + i, base + i + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_at_interpolates_between_stops() {
        let stops: Stops = &[(0.0, rgb(0x000000)), (2.0, rgb(0x808080))];
        assert_eq!(color_at(stops, -1.0), rgb(0x000000));
        assert_eq!(color_at(stops, 1.0), rgb(0x404040));
        assert_eq!(color_at(stops, 5.0), rgb(0x808080));
        assert_eq!(color_at(&[], 1.0), Color32::TRANSPARENT);
    }

    #[test]
    fn offset_polygon_insets_each_edge_by_its_own_width() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0));
        let points = rect_points(rect);
        let normals = [
            vec2(0.0, -1.0),
            vec2(1.0, 0.0),
            vec2(0.0, 1.0),
            vec2(-1.0, 0.0),
        ];
        // 上 1、右 2、下 3、左 4 だけ内側へ
        let inner = offset_polygon(&points, &normals, &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(
            inner,
            vec![
                pos2(4.0, 1.0),
                pos2(8.0, 1.0),
                pos2(8.0, 7.0),
                pos2(4.0, 7.0)
            ]
        );
    }
}
