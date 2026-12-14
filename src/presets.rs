//! Bibliothèque de réticules prêts à l'emploi.

use crate::config::*;
use crate::i18n::t;

pub struct Preset {
    pub name: &'static str,
    /// Rubrique de la bibliothèque (Statiques, Animés, Recul).
    pub group: &'static str,
    pub layers: Vec<Layer>,
}

impl Preset {
    pub fn animated(&self) -> bool {
        self.layers.iter().any(|l| l.is_animated())
    }
}

// --- Petits constructeurs ---------------------------------------------------

fn cross(length: f32, thickness: f32, gap: f32, color: Rgb) -> Layer {
    Layer {
        name: t("Croix").into(),
        kind: LayerKind::Cross,
        length,
        thickness,
        gap,
        color,
        ..Layer::new(LayerKind::Cross)
    }
}

fn dot(size: f32, color: Rgb) -> Layer {
    Layer {
        name: t("Point").into(),
        size,
        color,
        ..Layer::new(LayerKind::Dot)
    }
}

fn circle(radius: f32, thickness: f32, color: Rgb) -> Layer {
    Layer {
        name: t("Cercle").into(),
        radius,
        thickness,
        color,
        ..Layer::new(LayerKind::Circle)
    }
}

fn square(size: f32, thickness: f32, color: Rgb) -> Layer {
    Layer {
        name: t("Carré").into(),
        size,
        thickness,
        color,
        ..Layer::new(LayerKind::Square)
    }
}

/// Une des formes ajoutées en 1.4 (triangle, losange, chevron, arcs), dans cette couleur.
fn shape(kind: LayerKind, color: Rgb) -> Layer {
    Layer {
        color,
        ..Layer::new(kind)
    }
}

trait LayerExt {
    fn named(self, n: &str) -> Layer;
    /// Largeur et hauteur (losange, chevron) ou taille (triangle).
    fn sized(self, w: f32, h: f32) -> Layer;
    fn gap(self, g: f32) -> Layer;
    fn filled(self) -> Layer;
    /// Nombre d'arcs et étendue de chacun en degrés.
    fn arcs(self, n: u32, span: f32) -> Layer;
    fn radius(self, r: f32) -> Layer;
    /// Halo lumineux de cette taille, de la couleur de la forme.
    fn glow(self, size: f32) -> Layer;
    /// Animation supplémentaire, jouée en même temps que la première.
    fn also(self, a: Animation) -> Layer;
    /// Passe à cette couleur tant que le déclencheur est actif.
    fn color_to(self, trigger: Trigger, color: Rgb, dur: f32, ret: f32) -> Layer;
    fn no_outline(self) -> Layer;
    fn opacity(self, o: f32) -> Layer;
    fn rot(self, r: f32) -> Layer;
    fn round(self) -> Layer;
    fn smooth(self) -> Layer;
    fn crisp(self) -> Layer;
    fn arms(self, a: [bool; 4]) -> Layer;
    fn anim(self, effect: Effect, trigger: Trigger, amount: f32, dur: f32, ret: f32) -> Layer;
    fn moving(self, trigger: Trigger, dx: f32, dy: f32, dur: f32, ret: f32) -> Layer;
    fn per_arm(self, trigger: Trigger, gap: [f32; 4], len: [f32; 4], dur: f32, ret: f32) -> Layer;
    fn curve(self, c: Curve) -> Layer;
    fn delay(self, ms: f32) -> Layer;
    fn arm_shift(self, dx: [f32; 4], dy: [f32; 4]) -> Layer;
    fn at(self, x: f32, y: f32) -> Layer;
    fn on_key(self, vk: u32) -> Layer;
    fn arm_colors(self, colors: [Rgb; 4]) -> Layer;
}

impl LayerExt for Layer {
    fn sized(mut self, w: f32, h: f32) -> Layer {
        self.size = w;
        self.length = h;
        self
    }
    fn gap(mut self, g: f32) -> Layer {
        self.gap = g;
        self
    }
    fn filled(mut self) -> Layer {
        self.filled = true;
        self
    }
    fn arcs(mut self, n: u32, span: f32) -> Layer {
        self.segments = n;
        self.arc_span = span;
        self
    }
    fn radius(mut self, r: f32) -> Layer {
        self.radius = r;
        self
    }
    fn glow(mut self, size: f32) -> Layer {
        self.glow = true;
        self.glow_size = size;
        self
    }
    fn also(mut self, a: Animation) -> Layer {
        self.extra_anims.push(a);
        self
    }
    fn color_to(mut self, trigger: Trigger, color: Rgb, dur: f32, ret: f32) -> Layer {
        self.anim = color_anim(trigger, color, dur, ret);
        self
    }
    fn arm_colors(mut self, colors: [Rgb; 4]) -> Layer {
        self.arm_colors = Some(colors);
        self
    }
    fn on_key(mut self, vk: u32) -> Layer {
        self.anim.trigger = Trigger::KeyHeld;
        self.anim.key = vk;
        self
    }
    fn at(mut self, x: f32, y: f32) -> Layer {
        self.offset_x = x;
        self.offset_y = y;
        self
    }
    fn curve(mut self, c: Curve) -> Layer {
        self.anim.curve = c;
        self
    }
    fn delay(mut self, ms: f32) -> Layer {
        self.anim.delay_ms = ms;
        self
    }
    fn arm_shift(mut self, dx: [f32; 4], dy: [f32; 4]) -> Layer {
        self.anim.arm_dx = dx;
        self.anim.arm_dy = dy;
        self
    }
    fn named(mut self, n: &str) -> Layer {
        // Les calques des réticules fournis portent un nom dans la langue de l'interface.
        self.name = t(n).to_string();
        self
    }
    fn no_outline(mut self) -> Layer {
        self.outline = false;
        self
    }
    fn opacity(mut self, o: f32) -> Layer {
        self.opacity = o;
        self
    }
    fn rot(mut self, r: f32) -> Layer {
        self.rotation = r;
        self.antialias = true;
        self
    }
    fn round(mut self) -> Layer {
        self.round = true;
        self.antialias = true;
        self
    }
    fn smooth(mut self) -> Layer {
        self.antialias = true;
        self
    }
    fn crisp(mut self) -> Layer {
        self.antialias = false;
        self
    }
    fn arms(mut self, a: [bool; 4]) -> Layer {
        self.arms = a;
        self
    }
    fn anim(mut self, effect: Effect, trigger: Trigger, amount: f32, dur: f32, ret: f32) -> Layer {
        self.anim = Animation {
            effect,
            trigger,
            amount,
            duration_ms: dur,
            return_ms: ret,
            ..Default::default()
        };
        self
    }
    fn per_arm(
        mut self,
        trigger: Trigger,
        gap: [f32; 4],
        len: [f32; 4],
        dur: f32,
        ret: f32,
    ) -> Layer {
        self.anim = Animation {
            effect: Effect::Spread,
            trigger,
            per_arm: true,
            arm_gap: gap,
            arm_length: len,
            duration_ms: dur,
            return_ms: ret,
            ..Default::default()
        };
        self
    }
    fn moving(mut self, trigger: Trigger, dx: f32, dy: f32, dur: f32, ret: f32) -> Layer {
        self.anim = Animation {
            effect: Effect::Move,
            trigger,
            move_x: dx,
            move_y: dy,
            duration_ms: dur,
            return_ms: ret,
            ..Default::default()
        };
        self
    }
}

fn color_anim(trigger: Trigger, color: Rgb, dur: f32, ret: f32) -> Animation {
    Animation {
        effect: Effect::Color,
        trigger,
        color,
        duration_ms: dur,
        return_ms: ret,
        ..Default::default()
    }
}

/// Réticule du profil créé au premier lancement.
pub fn default_layers() -> Vec<Layer> {
    vec![cross(5.0, 2.0, 3.0, GREEN), dot(2.0, GREEN)]
}

pub fn all() -> Vec<Preset> {
    use Effect::*;
    use Trigger::*;
    let group = std::cell::Cell::new("Statiques");
    let p = |name: &'static str, layers: Vec<Layer>| Preset {
        name,
        group: group.get(),
        layers,
    };
    vec![
        // --- Statiques ---
        p("Classique", vec![cross(5.0, 2.0, 3.0, WHITE)]),
        p("Classique + point", default_layers()),
        p("Point", vec![dot(4.0, GREEN)]),
        p("Point rond", vec![dot(6.0, PINK).round()]),
        p("Plus compact", vec![cross(4.0, 2.0, 0.0, CYAN)]),
        p("Plus fin", vec![cross(6.0, 1.0, 0.0, WHITE)]),
        p(
            "Minimaliste",
            vec![cross(3.0, 1.0, 2.0, GREEN_YELLOW).no_outline()],
        ),
        p(
            "Croix en T",
            vec![cross(6.0, 2.0, 3.0, YELLOW).arms([false, true, true, true])],
        ),
        p("Croix en X", vec![cross(6.0, 2.0, 3.0, RED).rot(45.0)]),
        p(
            "Cercle + point",
            vec![circle(12.0, 1.5, WHITE), dot(2.0, WHITE)],
        ),
        p("Anneau", vec![circle(5.0, 1.5, GREEN)]),
        p(
            "Carré creux",
            vec![square(10.0, 1.0, WHITE), dot(2.0, WHITE)],
        ),
        p(
            "Sniper",
            vec![
                cross(40.0, 1.0, 14.0, RED).no_outline(),
                dot(2.0, RED).no_outline(),
            ],
        ),
        p(
            "Tactique",
            vec![
                circle(14.0, 1.0, WHITE).opacity(0.6),
                cross(8.0, 1.0, 18.0, WHITE),
                dot(2.0, WHITE),
            ],
        ),
        p(
            "Double croix",
            vec![
                cross(4.0, 2.0, 2.0, GREEN).named("Intérieur"),
                cross(3.0, 2.0, 10.0, GREEN).opacity(0.5).named("Extérieur"),
            ],
        ),
        // Une couleur par branche : la ligne horizontale ressort sur les murs, la
        // verticale sur le sol et le ciel.
        p(
            "Croix bicolore",
            vec![
                cross(6.0, 2.0, 3.0, WHITE).arm_colors([CYAN, WHITE, CYAN, WHITE]),
                dot(2.0, WHITE),
            ],
        ),
        // Formes de la version 1.4.
        p(
            "Chevron",
            vec![
                shape(LayerKind::Chevron, YELLOW).sized(16.0, 8.0).gap(2.0),
                dot(2.0, YELLOW),
            ],
        ),
        p(
            "Arcs de cercle",
            vec![
                shape(LayerKind::Arc, WHITE)
                    .radius(11.0)
                    .arcs(4, 50.0)
                    .rot(45.0),
                dot(2.0, WHITE),
            ],
        ),
        p(
            "Losange",
            vec![
                shape(LayerKind::Diamond, CYAN).sized(16.0, 16.0),
                dot(2.0, CYAN),
            ],
        ),
        p(
            "Triangle",
            vec![shape(LayerKind::Triangle, GREEN).sized(9.0, 9.0).filled()],
        ),
        p(
            "Néon",
            vec![
                cross(6.0, 2.0, 4.0, CYAN).no_outline().glow(5.0),
                dot(2.0, WHITE).no_outline().glow(4.0),
            ],
        ),
        // --- Animés ---
        {
            group.set("Animés");
            p(
                "Écart au tir",
                vec![
                    cross(5.0, 2.0, 3.0, WHITE).anim(Spread, LeftHeld, 8.0, 120.0, 250.0),
                    dot(2.0, WHITE),
                ],
            )
        },
        p(
            "Repère fixe",
            vec![
                dot(3.0, RED).round().named("Point fixe"),
                circle(9.0, 1.0, RED)
                    .named("Anneau au tir")
                    .anim(Appear, LeftHeld, 0.0, 60.0, 200.0),
            ],
        ),
        p(
            "Recul simulé",
            vec![
                dot(2.0, WHITE).named("Point fixe"),
                cross(4.0, 2.0, 4.0, CYAN)
                    .named("Croix mobile")
                    .moving(LeftHeld, 0.0, -10.0, 400.0, 250.0),
            ],
        ),
        p(
            "Recul vertical",
            vec![
                cross(5.0, 2.0, 3.0, WHITE).per_arm(
                    LeftHeld,
                    [12.0, 3.0, 0.0, 3.0],
                    [4.0, 0.0, 0.0, 0.0],
                    300.0,
                    200.0,
                ),
                dot(2.0, WHITE),
            ],
        ),
        p(
            "Pulsation",
            vec![
                dot(4.0, CYAN)
                    .round()
                    .anim(Pulse, Always, 60.0, 700.0, 700.0),
            ],
        ),
        p(
            "Respiration",
            vec![
                circle(10.0, 1.5, CYAN).anim(Pulse, Always, 20.0, 1200.0, 1200.0),
                dot(2.0, CYAN),
            ],
        ),
        p(
            "Rotation",
            vec![
                cross(7.0, 2.0, 4.0, PINK)
                    .rot(45.0)
                    .anim(Rotate, Always, 120.0, 0.0, 0.0),
                dot(2.0, PINK),
            ],
        ),
        p(
            "Arc-en-ciel",
            vec![
                cross(6.0, 2.0, 3.0, WHITE).anim(Rainbow, Always, 0.0, 3000.0, 0.0),
                dot(2.0, WHITE).anim(Rainbow, Always, 0.0, 3000.0, 0.0),
            ],
        ),
        p(
            "Masqué en visée",
            vec![
                cross(6.0, 2.0, 4.0, GREEN).anim(Disappear, RightHeld, 0.0, 60.0, 120.0),
                dot(2.0, GREEN).smooth(),
            ],
        ),
        // Touches du clavier : effet visuel tant que la touche est maintenue.
        p(
            "Saut : s'ouvre (Espace)",
            vec![
                cross(5.0, 2.0, 3.0, WHITE)
                    .anim(Spread, LeftHeld, 10.0, 120.0, 300.0)
                    .on_key(0x20),
                dot(2.0, WHITE),
            ],
        ),
        p(
            "Accroupi : se resserre (Ctrl)",
            vec![
                cross(5.0, 2.0, 6.0, CYAN)
                    .anim(Spread, LeftHeld, -4.0, 150.0, 200.0)
                    .on_key(0x11),
                dot(2.0, CYAN),
            ],
        ),
        // Couleur animée et animations multiples (version 1.4).
        p(
            "Rouge au tir",
            vec![
                cross(5.0, 2.0, 3.0, WHITE).color_to(LeftHeld, RED, 80.0, 200.0),
                dot(2.0, WHITE).color_to(LeftHeld, RED, 80.0, 200.0),
            ],
        ),
        p(
            "Tir + saut",
            vec![
                cross(5.0, 2.0, 3.0, GREEN)
                    .named("Croix (s'écarte au tir, jaune en sautant)")
                    .anim(Spread, LeftHeld, 6.0, 120.0, 250.0)
                    .also(Animation {
                        key: 0x20,
                        ..color_anim(KeyHeld, YELLOW, 100.0, 250.0)
                    }),
                dot(2.0, GREEN),
            ],
        ),
        p(
            "Arcs tournants",
            vec![
                shape(LayerKind::Arc, CYAN)
                    .radius(11.0)
                    .arcs(3, 70.0)
                    .named("Arcs (tournent et s'ouvrent au tir)")
                    .anim(Rotate, Always, 60.0, 0.0, 0.0)
                    .also(Animation {
                        effect: Spread,
                        trigger: LeftHeld,
                        amount: 5.0,
                        duration_ms: 120.0,
                        return_ms: 250.0,
                        ..Default::default()
                    }),
                dot(2.0, WHITE),
            ],
        ),
        // --- Recul : le centre ou la barre du haut monte au clic gauche maintenu ---
        // Effet purement visuel, piloté par le seul bouton de la souris : il montre
        // la montée typique d'une rafale, pas le recul réel d'une arme précise.
        {
            group.set("Recul");
            p(
                "Recul : point qui monte",
                vec![
                    cross(5.0, 2.0, 5.0, WHITE)
                        .arms([false, true, true, true])
                        .named("Croix fixe (sans haut)"),
                    dot(2.0, GREEN)
                        .named("Point de recul")
                        .moving(LeftHeld, 0.0, -12.0, 450.0, 180.0),
                ],
            )
        },
        p(
            "Recul : barre haute",
            vec![
                cross(5.0, 2.0, 3.0, GREEN)
                    .named("Croix (barre haute mobile)")
                    .per_arm(LeftHeld, [10.0, 0.0, 0.0, 0.0], [0.0; 4], 350.0, 180.0),
                dot(2.0, GREEN),
            ],
        ),
        p(
            "Recul : barre étirée",
            vec![
                cross(5.0, 2.0, 3.0, CYAN)
                    .named("Croix (barre haute étirée)")
                    .per_arm(
                        LeftHeld,
                        [6.0, 0.0, 0.0, 0.0],
                        [6.0, 0.0, 0.0, 0.0],
                        400.0,
                        200.0,
                    ),
                dot(2.0, CYAN),
            ],
        ),
        p(
            "Recul : centre et barre",
            vec![
                cross(5.0, 2.0, 4.0, WHITE)
                    .named("Croix (barre haute mobile)")
                    .per_arm(LeftHeld, [10.0, 0.0, 0.0, 0.0], [0.0; 4], 400.0, 200.0),
                dot(2.0, RED)
                    .named("Point de recul")
                    .moving(LeftHeld, 0.0, -6.0, 400.0, 200.0),
            ],
        ),
        p(
            "Recul : fantôme",
            vec![
                cross(5.0, 2.0, 3.0, WHITE)
                    .named("Repère fixe")
                    .opacity(0.35)
                    .no_outline(),
                cross(5.0, 2.0, 3.0, GREEN)
                    .named("Croix de recul")
                    .moving(LeftHeld, 0.0, -9.0, 450.0, 200.0),
                dot(2.0, GREEN)
                    .named("Point de recul")
                    .moving(LeftHeld, 0.0, -9.0, 450.0, 200.0),
            ],
        ),
        p(
            "Recul : anneau qui monte",
            vec![
                circle(6.0, 1.0, GREEN)
                    .crisp()
                    .named("Anneau de recul")
                    .moving(LeftHeld, 0.0, -8.0, 450.0, 200.0),
                dot(2.0, WHITE).named("Point fixe"),
            ],
        ),
        // --- Recul avec la barre du bas ---
        p(
            "Recul : barres verticales",
            vec![
                cross(5.0, 2.0, 3.0, GREEN)
                    .named("Croix (haut et bas s'écartent)")
                    .per_arm(LeftHeld, [10.0, 0.0, 7.0, 0.0], [0.0; 4], 350.0, 180.0),
                dot(2.0, GREEN),
            ],
        ),
        p(
            "Recul : colonne qui monte",
            vec![
                cross(5.0, 2.0, 4.0, WHITE)
                    .named("Croix (haut et bas montent)")
                    .per_arm(LeftHeld, [9.0, 0.0, -9.0, 0.0], [0.0; 4], 400.0, 200.0),
                dot(2.0, RED)
                    .named("Point de recul")
                    .moving(LeftHeld, 0.0, -9.0, 400.0, 200.0),
            ],
        ),
        p(
            "Recul : haut + bas étiré",
            vec![
                cross(5.0, 2.0, 3.0, CYAN)
                    .named("Croix (haut monte, bas s'étire)")
                    .per_arm(
                        LeftHeld,
                        [8.0, 0.0, 0.0, 0.0],
                        [0.0, 0.0, 6.0, 0.0],
                        400.0,
                        200.0,
                    ),
                dot(2.0, CYAN),
            ],
        ),
        p(
            "Recul : vertical étiré",
            vec![
                cross(4.0, 2.0, 3.0, PINK)
                    .named("Croix (haut et bas s'allongent)")
                    .per_arm(
                        LeftHeld,
                        [4.0, 0.0, 4.0, 0.0],
                        [5.0, 0.0, 5.0, 0.0],
                        400.0,
                        200.0,
                    ),
                dot(2.0, PINK),
            ],
        ),
        p(
            "Recul : barre basse",
            vec![
                cross(5.0, 2.0, 3.0, YELLOW)
                    .named("Croix (barre basse mobile)")
                    .per_arm(LeftHeld, [0.0, 0.0, 9.0, 0.0], [0.0; 4], 350.0, 180.0),
                dot(2.0, YELLOW),
            ],
        ),
        p(
            "Recul : ancre basse",
            vec![
                cross(7.0, 2.0, 4.0, WHITE)
                    .arms([false, false, true, false])
                    .named("Barre basse fixe"),
                cross(5.0, 2.0, 4.0, GREEN)
                    .arms([true, true, false, true])
                    .named("Haut et côtés (recul)")
                    .moving(LeftHeld, 0.0, -8.0, 450.0, 200.0),
                dot(2.0, GREEN)
                    .named("Point de recul")
                    .moving(LeftHeld, 0.0, -8.0, 450.0, 200.0),
            ],
        ),
        // --- Courbes, délai et déplacement libre des branches ---
        p(
            "Recul : coup sec",
            vec![
                cross(5.0, 2.0, 3.0, GREEN)
                    .named("Croix (coup sec)")
                    .per_arm(LeftHeld, [10.0, 0.0, 0.0, 0.0], [0.0; 4], 140.0, 260.0)
                    .curve(Curve::Snap),
                dot(2.0, GREEN),
            ],
        ),
        p(
            "Recul : rafale seulement",
            vec![
                cross(5.0, 2.0, 3.0, WHITE)
                    .named("Croix (après 150 ms de tir)")
                    .per_arm(LeftHeld, [10.0, 0.0, 6.0, 0.0], [0.0; 4], 350.0, 200.0)
                    .delay(150.0),
                dot(2.0, RED),
            ],
        ),
        p(
            "Recul : dérive",
            vec![
                cross(5.0, 2.0, 3.0, CYAN)
                    .named("Croix (haut monte en biais)")
                    .per_arm(LeftHeld, [9.0, 0.0, 0.0, 0.0], [0.0; 4], 400.0, 220.0)
                    .arm_shift([4.0, 0.0, 0.0, 0.0], [0.0; 4]),
                dot(2.0, CYAN),
            ],
        ),
        p(
            "Recul : ressort",
            vec![
                cross(5.0, 2.0, 4.0, YELLOW)
                    .named("Croix (rebond)")
                    .per_arm(LeftHeld, [9.0, 0.0, -9.0, 0.0], [0.0; 4], 380.0, 320.0)
                    .curve(Curve::Bounce),
                dot(2.0, YELLOW)
                    .named("Point de recul")
                    .moving(LeftHeld, 0.0, -9.0, 380.0, 320.0)
                    .curve(Curve::Bounce),
            ],
        ),
        p(
            "Recul : paliers",
            vec![
                cross(4.0, 2.0, 3.0, GREEN),
                cross(2.0, 2.0, 0.0, GREEN)
                    .named("Palier 120")
                    .arms([false, true, false, true])
                    .at(0.0, -11.0)
                    .anim(Appear, LeftHeld, 100.0, 60.0, 150.0)
                    .delay(120.0),
                cross(2.0, 2.0, 0.0, GREEN)
                    .named("Palier 300")
                    .arms([false, true, false, true])
                    .at(0.0, -15.0)
                    .anim(Appear, LeftHeld, 100.0, 60.0, 150.0)
                    .delay(300.0),
                cross(2.0, 2.0, 0.0, GREEN)
                    .named("Palier 480")
                    .arms([false, true, false, true])
                    .at(0.0, -19.0)
                    .anim(Appear, LeftHeld, 100.0, 60.0, 150.0)
                    .delay(480.0),
                dot(2.0, GREEN),
            ],
        ),
        p(
            "Recul : jauge",
            vec![
                cross(5.0, 2.0, 3.0, WHITE),
                dot(2.0, WHITE),
                cross(16.0, 2.0, 0.0, YELLOW)
                    .named("Fond de jauge")
                    .arms([true, false, false, false])
                    .at(14.0, 8.0)
                    .opacity(0.25)
                    .no_outline(),
                cross(1.0, 2.0, 0.0, YELLOW)
                    .named("Jauge de tir")
                    .arms([true, false, false, false])
                    .at(14.0, 8.0)
                    .per_arm(LeftHeld, [0.0; 4], [15.0, 0.0, 0.0, 0.0], 1500.0, 300.0)
                    .curve(Curve::Linear),
            ],
        ),
        p(
            "Recul : cercle qui s'ouvre",
            vec![
                circle(4.0, 1.5, CYAN)
                    .named("Cercle (s'ouvre au tir)")
                    .anim(Spread, LeftHeld, 6.0, 180.0, 260.0)
                    .curve(Curve::Snap),
                dot(2.0, CYAN),
            ],
        ),
        p(
            "Recul : T levé",
            vec![
                cross(6.0, 2.0, 3.0, WHITE)
                    .named("T (barre qui se lève)")
                    .arms([false, true, true, true])
                    .per_arm(LeftHeld, [0.0, 0.0, 6.0, 0.0], [0.0; 4], 380.0, 220.0)
                    .arm_shift([0.0; 4], [0.0, -6.0, 0.0, -6.0]),
                dot(2.0, RED),
            ],
        ),
        p(
            "Recul : traînée",
            vec![
                cross(5.0, 2.0, 3.0, GREEN)
                    .named("Croix sans branche haute")
                    .arms([false, true, true, true]),
                dot(2.0, GREEN)
                    .named("Traînée")
                    .opacity(0.3)
                    .no_outline()
                    .moving(LeftHeld, 0.0, -15.0, 400.0, 200.0)
                    .delay(180.0),
                dot(2.0, GREEN)
                    .named("Traînée")
                    .opacity(0.55)
                    .no_outline()
                    .moving(LeftHeld, 0.0, -10.0, 400.0, 200.0)
                    .delay(90.0),
                dot(2.0, GREEN)
                    .named("Traînée")
                    .opacity(0.8)
                    .no_outline()
                    .moving(LeftHeld, 0.0, -5.0, 400.0, 200.0)
                    .delay(0.0),
                dot(2.0, GREEN),
            ],
        ),
        p(
            "Recul + visée",
            vec![
                cross(6.0, 2.0, 7.0, WHITE)
                    .named("Croix (se resserre en visant)")
                    .per_arm(RightHeld, [-3.0; 4], [0.0; 4], 150.0, 150.0),
                dot(2.0, RED)
                    .named("Point de recul (au tir)")
                    .moving(LeftHeld, 0.0, -5.0, 450.0, 200.0),
            ],
        ),
    ]
}
