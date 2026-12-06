//! Ícones do Piano Tutor (Bancada 2.0, ADR-0019).
//!
//! - **Interface** (abrir, avançar, buscar, tema, Ribbon…): vêm do catálogo da Bancada
//!   (`FamiliaDeIcones::com_base`), no traço da família do tema.
//! - **Música** (piano, acordes, partitura, instrumentos, dedos, MIDI…): glifos próprios, SVGs em
//!   `assets/icones/svg` (grade 24×24, traço 1,5) convertidos numa fonte por
//!   `scripts/gerar-icones.py`. O glifo do app vence o do catálogo quando o nome coincide
//!   (`teclado` aqui é o instrumento, não o teclado do computador).
//!
//! **PUA:** a fonte própria e o catálogo da Bancada usam os mesmos códigos (U+E000…). Um glifo
//! só tem sentido com a família dele: desenhe sempre por [`icone`], [`com_texto`] ou
//! [`glifo_e_familia`], nunca o código solto numa fonte proporcional.

use bancada_casca::FamiliaDeIcones;
use bancada_casca::egui::text::LayoutJob;
use bancada_casca::egui::{self, FontFamily, FontId, RichText};
use std::sync::OnceLock;

/// A fonte gerada (glifos na área de uso privado, U+E000 em diante).
pub const FONTE: &[u8] = include_bytes!("../../../assets/icones/piano-tutor-icones.ttf");
/// `nome<TAB>código hexadecimal`, uma linha por ícone de domínio.
pub const MAPA: &str = include_str!("../../../assets/icones/mapa.txt");

/// Pares (nome, glifo) do mapa. Linhas malformadas são ignoradas.
pub fn pares() -> impl Iterator<Item = (&'static str, char)> {
    MAPA.lines().filter_map(|l| {
        let (nome, cod) = l.split_once('\t')?;
        let c = char::from_u32(u32::from_str_radix(cod.trim(), 16).ok()?)?;
        Some((nome.trim(), c))
    })
}

/// A família de ícones para a `ConfigCasca`: os glifos de música do app sobre o catálogo da
/// Bancada.
pub fn familia() -> FamiliaDeIcones {
    let glifos: Vec<(String, String)> = pares()
        .map(|(n, c)| (n.to_owned(), c.to_string()))
        .collect();
    glifos
        .iter()
        .fold(FamiliaDeIcones::com_fonte(FONTE.to_vec()), |f, (n, g)| {
            f.glifo(n.as_str(), g.as_str())
        })
        .com_base()
}

fn familia_estatica() -> &'static FamiliaDeIcones {
    static F: OnceLock<FamiliaDeIcones> = OnceLock::new();
    F.get_or_init(familia)
}

/// O glifo de um ícone (do app ou do catálogo da Bancada) e a família de fonte que o desenha.
pub fn glifo_e_familia(nome: &str) -> Option<(&'static str, FontFamily)> {
    familia_estatica().glifo_e_familia(nome)
}

/// Como [`glifo_e_familia`], mas só quando as famílias de ícones já estão no `Context`: no
/// primeiro quadro a casca acabou de pedir as fontes (`add_font` vale a partir da passada
/// seguinte) e desenhar com uma família nomeada ausente faz o egui entrar em pânico.
fn pronto(ctx: &egui::Context, nome: &str) -> Option<(&'static str, FontFamily)> {
    if familia_estatica().pronta(ctx) {
        glifo_e_familia(nome)
    } else {
        None
    }
}

/// O ícone como `RichText` na família certa (vazio se o nome não existe ou se as fontes ainda
/// não chegaram).
pub fn icone(ctx: &egui::Context, nome: &str) -> RichText {
    match pronto(ctx, nome) {
        Some((g, f)) => RichText::new(g).family(f),
        None => RichText::new(""),
    }
}

/// A `FontId` de um ícone em `tamanho` e o glifo, para quem pinta direto no `Painter`.
pub fn fonte_do_icone(
    ctx: &egui::Context,
    nome: &str,
    tamanho: f32,
) -> Option<(&'static str, FontId)> {
    pronto(ctx, nome).map(|(g, f)| (g, FontId::new(tamanho, f)))
}

/// Ícone seguido de texto numa linha só (rótulos de botão, combo e lista), cada um na sua
/// fonte. `tamanho` vale para os dois; a cor vem do widget.
pub fn com_texto(ctx: &egui::Context, nome: &str, texto: &str, tamanho: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let formato = |familia: FontFamily| egui::TextFormat {
        font_id: FontId::new(tamanho, familia),
        color: egui::Color32::PLACEHOLDER,
        valign: egui::Align::Center,
        ..Default::default()
    };
    if let Some((g, f)) = pronto(ctx, nome) {
        job.append(g, 0.0, formato(f));
        job.append("  ", 0.0, formato(FontFamily::Proportional));
    }
    job.append(texto, 0.0, formato(FontFamily::Proportional));
    job
}

/// Ícone da janela (128×128 RGBA), desenhado em código com a mesma geometria de
/// `assets/icones/piano-tutor.svg` (grade 256): quadrado azul arredondado com teclado branco.
pub fn icone_janela() -> bancada_casca::egui::IconData {
    const L: usize = 128;
    const SS: usize = 4; // superamostragem por eixo
    let mut rgba = vec![0u8; L * L * 4];
    for y in 0..L {
        for x in 0..L {
            let (mut fundo, mut branco) = (0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    // Coordenadas na grade 256 do SVG.
                    let gx = (x as f32 + (sx as f32 + 0.5) / SS as f32) * 2.0;
                    let gy = (y as f32 + (sy as f32 + 0.5) / SS as f32) * 2.0;
                    if dentro_arredondado(gx, gy, 16.0, 16.0, 224.0, 224.0, 52.0) {
                        fundo += 1;
                        if branco_do_logo(gx, gy) {
                            branco += 1;
                        }
                    }
                }
            }
            let total = (SS * SS) as f32;
            let a = fundo as f32 / total;
            let w = if fundo == 0 {
                0.0
            } else {
                branco as f32 / fundo as f32
            };
            let t = y as f32 / L as f32;
            let azul = [
                90.0 + (32.0 - 90.0) * t,
                170.0 + (121.0 - 170.0) * t,
                247.0 + (214.0 - 247.0) * t,
            ];
            let i = (y * L + x) * 4;
            for c in 0..3 {
                rgba[i + c] = (azul[c] + (255.0 - azul[c]) * w).round() as u8;
            }
            rgba[i + 3] = (a * 255.0).round() as u8;
        }
    }
    bancada_casca::egui::IconData {
        rgba,
        width: L as u32,
        height: L as u32,
    }
}

fn dentro_arredondado(x: f32, y: f32, x0: f32, y0: f32, l: f32, a: f32, r: f32) -> bool {
    let cx = x.clamp(x0 + r, x0 + l - r);
    let cy = y.clamp(y0 + r, y0 + a - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn branco_do_logo(x: f32, y: f32) -> bool {
    // Contorno do teclado (traço 10 em volta de 52,78 152×108 r12).
    let fora = dentro_arredondado(x, y, 47.0, 73.0, 162.0, 118.0, 17.0);
    let dentro = dentro_arredondado(x, y, 57.0, 83.0, 142.0, 98.0, 7.0);
    let contorno = fora && !dentro;
    let pretas = [80.0, 120.0, 160.0]
        .iter()
        .any(|&px| x >= px && x <= px + 16.0 && (78.0..=140.0).contains(&y));
    let divisorias = [88.0, 128.0, 168.0]
        .iter()
        .any(|&dx| (x - dx).abs() <= 4.0 && (136.0..=190.0).contains(&y));
    contorno || pretas || divisorias
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mapa_tem_os_icones_usados_pelo_app_e_pela_casca() {
        for nome in [
            "inicio",
            "midi",
            "teclado",
            "calibrar",
            "exercicios",
            "acordes",
            "ritmos",
            "gravar",
            "partitura",
            "timbres",
            "panico",
            "sobre",
            "tema",
            "voltar",
            "avancar",
            "buscar",
            "piano",
            "expandir",
        ] {
            assert!(glifo_e_familia(nome).is_some(), "falta o ícone {nome}");
        }
        let codigos: std::collections::HashSet<char> = pares().map(|(_, c)| c).collect();
        assert_eq!(codigos.len(), pares().count(), "códigos únicos");
        assert!(pares().all(|(_, c)| ('\u{E000}'..='\u{F8FF}').contains(&c)));
    }

    #[test]
    fn icone_da_janela_tem_canto_transparente_e_centro_opaco() {
        let i = icone_janela();
        assert_eq!((i.width, i.height, i.rgba.len()), (128, 128, 128 * 128 * 4));
        assert_eq!(i.rgba[3], 0, "canto transparente");
        let centro = (64 * 128 + 64) * 4;
        assert_eq!(i.rgba[centro + 3], 255);
    }

    #[test]
    fn interface_vem_do_catalogo_e_musica_da_fonte_do_app() {
        let do_app = familia_estatica().familia();
        for nome in [
            "abrir", "avancar", "buscar", "tema", "voltar", "salvar", "volume",
        ] {
            let (_, f) = glifo_e_familia(nome).expect(nome);
            assert_ne!(f, do_app, "{nome} deveria vir do catálogo da Bancada");
            assert!(
                pares().all(|(n, _)| n != nome),
                "{nome} ainda está no mapa do app"
            );
        }
        for nome in [
            "piano",
            "acordes",
            "partitura",
            "dedos",
            "teclado",
            "midi",
            "orgao",
        ] {
            let (_, f) = glifo_e_familia(nome).expect(nome);
            assert_eq!(f, do_app, "{nome} é glifo de música do app");
        }
    }

    #[test]
    fn fonte_e_um_truetype() {
        assert_eq!(&FONTE[..4], &[0, 1, 0, 0]);
    }
}
