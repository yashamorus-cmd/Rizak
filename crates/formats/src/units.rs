/// Одиниці креслення.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    Mm,
    Cm,
    M,
    Inch,
    Foot,
    Mil,
    Micron,
    /// Піксель SVG: 1/96 дюйма.
    Px,
}

impl Units {
    pub const ALL: [Units; 8] = [Units::Mm, Units::Cm, Units::M, Units::Inch, Units::Foot, Units::Mil, Units::Micron, Units::Px];

    pub fn to_mm(self) -> f64 {
        match self {
            Units::Mm => 1.0,
            Units::Cm => 10.0,
            Units::M => 1000.0,
            Units::Inch => 25.4,
            Units::Foot => 304.8,
            Units::Mil => 0.0254,
            Units::Micron => 0.001,
            Units::Px => 25.4 / 96.0,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Units::Mm => "міліметри",
            Units::Cm => "сантиметри",
            Units::M => "метри",
            Units::Inch => "дюйми",
            Units::Foot => "фути",
            Units::Mil => "міли (0,001 дюйма)",
            Units::Micron => "мікрони",
            Units::Px => "пікселі (1/96 дюйма)",
        }
    }
    /// Код $INSUNITS; 0 і рідкісні одиниці — None, тоді питаємо людину.
    pub fn from_insunits(code: i16) -> Option<Units> {
        Some(match code {
            1 => Units::Inch,
            2 => Units::Foot,
            4 => Units::Mm,
            5 => Units::Cm,
            6 => Units::M,
            9 => Units::Mil,
            13 => Units::Micron,
            _ => return None,
        })
    }
}
