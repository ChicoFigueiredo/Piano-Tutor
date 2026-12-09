//! Pauta dupla (clave de sol em cima, de fá embaixo) desenhada à mão para a tela Leitura: notas
//! naturais com linhas suplementares, cada uma numa posição horizontal e com cor própria. Serve à
//! pergunta (uma ou duas notas) e ao mapa de calor (a escala inteira, colorida pelo erro).
//! Claves e cabeças de nota são glifos da Bravura (origem SMuFL: a linha de base é a posição da
//! nota na pauta), pelo mesmo caminho da Partitura.

use crate::leitura::{Pauta, diatonica};
use crate::partitura_visual::adaptador_egui::pintar_glifo;
use bancada_casca::egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

/// Clave de sol (SMuFL `gClef`).
const CLAVE_SOL: char = '\u{E050}';
/// Clave de fá (SMuFL `fClef`).
const CLAVE_FA: char = '\u{E062}';
/// Semibreve (SMuFL `noteheadWhole`).
const SEMIBREVE: char = '\u{E0A2}';
/// Sustenido e bemol (SMuFL `accidentalSharp`, `accidentalFlat`), para as teclas pretas.
const SUSTENIDO: char = '\u{E262}';
const BEMOL: char = '\u{E260}';
/// Meia largura da semibreve, em espaços.
const MEIA_CABECA: f32 = 0.84;

/// Posição diatônica da linha de baixo de cada pauta (Mi acima do Dó central; Sol grave).
const BASE_SOL: i32 = 37;
const BASE_FA: i32 = 25;

/// Espaços acima da pauta de sol, entre as pautas e abaixo da de fá.
const MARGEM_TOPO: f32 = 4.5;
const VAO: f32 = 5.0;
const MARGEM_BAIXO: f32 = 4.0;
/// Largura reservada às claves, em espaços.
pub const LARGURA_CLAVES: f32 = 4.0;

/// Altura total da pauta dupla, em espaços.
pub const ALTURA_EM_ESPACOS: f32 = MARGEM_TOPO + 4.0 + VAO + 4.0 + MARGEM_BAIXO;

/// Uma nota a desenhar.
#[derive(Clone, Debug)]
pub struct NotaDesenhada {
    pub midi: u8,
    pub pauta: Pauta,
    /// Posição horizontal, de 0 (logo depois das claves) a 1 (fim da pauta).
    pub x: f32,
    pub cor: Color32,
    /// Texto curto abaixo da pauta de fá, na coluna da nota (o mapa usa o nome da nota).
    pub legenda: Option<String>,
    /// Texto acima da pauta de sol, na coluna da nota ("certa", "você tocou").
    pub marca: Option<String>,
}

/// Geometria de uma pauta dupla já posta na tela.
struct Geo {
    rect: Rect,
    esp: f32,
    x0: f32,
}

impl Geo {
    fn y_linha_de_baixo(&self, p: Pauta) -> f32 {
        let topo_sol = self.rect.top() + MARGEM_TOPO * self.esp;
        match p {
            Pauta::Sol => topo_sol + 4.0 * self.esp,
            Pauta::Fa => topo_sol + (4.0 + VAO + 4.0) * self.esp,
        }
    }

    /// `y` de uma posição diatônica na pauta.
    fn y(&self, p: Pauta, d: i32) -> f32 {
        let base = match p {
            Pauta::Sol => BASE_SOL,
            Pauta::Fa => BASE_FA,
        };
        self.y_linha_de_baixo(p) - (d - base) as f32 * self.esp / 2.0
    }

    fn x(&self, frac: f32) -> f32 {
        let largura = self.rect.right() - self.x0 - 4.0 * self.esp;
        self.x0 + 1.5 * self.esp + frac.clamp(0.0, 1.0) * largura
    }
}

/// Desenha a pauta dupla com as notas, ocupando `largura` x a altura que o `esp` pede.
pub fn desenhar(
    ui: &mut Ui,
    largura: f32,
    esp: f32,
    tinta: Color32,
    notas: &[NotaDesenhada],
) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(largura, ALTURA_EM_ESPACOS * esp), Sense::hover());
    let painter = ui.painter_at(rect);
    let geo = Geo {
        rect,
        esp,
        x0: rect.left() + LARGURA_CLAVES * esp,
    };
    let traco = Stroke::new((esp * 0.12).max(1.0), tinta);
    for p in [Pauta::Sol, Pauta::Fa] {
        let base = geo.y_linha_de_baixo(p);
        for k in 0..5 {
            let y = base - k as f32 * esp;
            painter.line_segment(
                [pos2(rect.left() + 2.0, y), pos2(rect.right() - 2.0, y)],
                traco,
            );
        }
    }
    // Barra da chave unindo as duas pautas.
    let topo = geo.y_linha_de_baixo(Pauta::Sol) - 4.0 * esp;
    let fundo = geo.y_linha_de_baixo(Pauta::Fa);
    painter.line_segment(
        [
            pos2(rect.left() + 2.0, topo),
            pos2(rect.left() + 2.0, fundo),
        ],
        traco,
    );
    painter.line_segment(
        [
            pos2(rect.right() - 2.0, topo),
            pos2(rect.right() - 2.0, fundo),
        ],
        traco,
    );
    // Claves: a de sol na 2ª linha (Sol), a de fá na 4ª (Fá).
    let xc = rect.left() + 0.8 * esp;
    pintar_glifo(
        &painter,
        pos2(xc, geo.y_linha_de_baixo(Pauta::Sol) - esp),
        esp,
        CLAVE_SOL,
        1.0,
        tinta,
    );
    pintar_glifo(
        &painter,
        pos2(xc, geo.y_linha_de_baixo(Pauta::Fa) - 3.0 * esp),
        esp,
        CLAVE_FA,
        1.0,
        tinta,
    );

    for n in notas {
        let Some((d, acidente)) = grafia(n.midi) else {
            continue;
        };
        let x = geo.x(n.x);
        let y = geo.y(n.pauta, d);
        let base = match n.pauta {
            Pauta::Sol => BASE_SOL,
            Pauta::Fa => BASE_FA,
        };
        // Linhas suplementares: abaixo (posições pares abaixo da linha de baixo) e acima.
        let suplementar = Stroke::new(traco.width, tinta);
        let mut pos = base - 2;
        while pos >= d {
            let yy = geo.y(n.pauta, pos);
            painter.line_segment(
                [pos2(x - 1.5 * esp, yy), pos2(x + 1.5 * esp, yy)],
                suplementar,
            );
            pos -= 2;
        }
        let mut pos = base + 10;
        while pos <= d {
            let yy = geo.y(n.pauta, pos);
            painter.line_segment(
                [pos2(x - 1.5 * esp, yy), pos2(x + 1.5 * esp, yy)],
                suplementar,
            );
            pos += 2;
        }
        pintar_glifo(
            &painter,
            pos2(x - MEIA_CABECA * esp, y),
            esp,
            SEMIBREVE,
            1.0,
            n.cor,
        );
        if let Some(a) = acidente {
            pintar_glifo(&painter, pos2(x - 2.6 * esp, y), esp, a, 1.0, n.cor);
        }
        if let Some(t) = &n.legenda {
            painter.text(
                pos2(x, rect.bottom() - 0.3 * esp),
                Align2::CENTER_BOTTOM,
                t,
                FontId::proportional((esp * 0.95).max(9.0)),
                n.cor,
            );
        }
        if let Some(t) = &n.marca {
            painter.text(
                pos2(x, rect.top() + 0.2 * esp),
                Align2::CENTER_TOP,
                t,
                FontId::proportional((esp * 1.1).max(11.0)),
                n.cor,
            );
        }
    }
    rect
}

/// Ponto central de uma nota (para testes de geometria).
/// Posição diatônica e acidente de uma nota: as naturais sem acidente; das pretas, Mi♭ e Si♭
/// com bemol (a grafia usual) e as outras com sustenido.
pub fn grafia(m: u8) -> Option<(i32, Option<char>)> {
    if let Some(d) = diatonica(m) {
        return Some((d, None));
    }
    match m % 12 {
        3 | 10 => Some((diatonica(m.checked_add(1)?)?, Some(BEMOL))),
        _ => Some((diatonica(m.checked_sub(1)?)?, Some(SUSTENIDO))),
    }
}

pub fn centro(rect: Rect, esp: f32, n: &NotaDesenhada) -> Option<Pos2> {
    let geo = Geo {
        rect,
        esp,
        x0: rect.left() + LARGURA_CLAVES * esp,
    };
    Some(pos2(geo.x(n.x), geo.y(n.pauta, grafia(n.midi)?.0)))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn nota(midi: u8, pauta: Pauta) -> NotaDesenhada {
        NotaDesenhada {
            midi,
            pauta,
            x: 0.5,
            cor: Color32::BLACK,
            legenda: None,
            marca: None,
        }
    }

    #[test]
    fn notas_caem_nas_linhas_certas() {
        let esp = 10.0;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, ALTURA_EM_ESPACOS * esp));
        let y = |m, p| centro(rect, esp, &nota(m, p)).expect("natural").y;
        let topo_sol = MARGEM_TOPO * esp;
        // Clave de sol: Mi na linha de baixo, Sol na 2ª, Fá na 5ª; Dó central uma linha abaixo.
        assert_eq!(y(64, Pauta::Sol), topo_sol + 40.0);
        assert_eq!(y(67, Pauta::Sol), topo_sol + 30.0);
        assert_eq!(y(77, Pauta::Sol), topo_sol);
        assert_eq!(y(60, Pauta::Sol), topo_sol + 50.0);
        // Clave de fá: Sol grave na linha de baixo, Fá na 4ª, Lá na 5ª; Dó central acima.
        let base_fa = topo_sol + (4.0 + VAO + 4.0) * esp;
        assert_eq!(y(43, Pauta::Fa), base_fa);
        assert_eq!(y(53, Pauta::Fa), base_fa - 30.0);
        assert_eq!(y(57, Pauta::Fa), base_fa - 40.0);
        assert_eq!(y(60, Pauta::Fa), base_fa - 50.0);
        // As notas extremas cabem no retângulo.
        assert!(y(84, Pauta::Sol) > 0.0 && y(36, Pauta::Fa) < rect.bottom());
    }

    #[test]
    fn pretas_ganham_sustenido_ou_bemol() {
        assert_eq!(grafia(60), Some((35, None)));
        assert_eq!(grafia(61), Some((35, Some(SUSTENIDO))));
        assert_eq!(grafia(66), Some((38, Some(SUSTENIDO))));
        assert_eq!(grafia(70), Some((41, Some(BEMOL))), "Si♭ na linha do Si");
        assert_eq!(grafia(63), Some((37, Some(BEMOL))), "Mi♭ na linha do Mi");
    }
}
