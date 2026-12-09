//! Tela Leitura: treino de leitura de partitura na pauta dupla, avaliado pelo teclado MIDI.
//! A lógica (níveis, fila de erros, histórico) está em [`crate::leitura`].

use crate::espelho::EstadoEspelho;
use crate::leitura::{
    APROVEITAMENTO_PARA_SUBIR, EstadoLeitura, FAIXA_FA, FAIXA_SOL, Fase, ITENS_POR_RODADA, NIVEIS,
    Pauta, Resultado, dia_de_hoje, natural, nome, notas,
};
use crate::pauta_leitura::{self, NotaDesenhada};
use crate::som::ServicoSom;
use crate::tela_espelho::{desenhar_teclado_embutido, processar_teclado_do_pc};
use bancada_casca::egui::{Button, Color32, ComboBox, Key, Modifiers, RichText, ScrollArea, Ui};
use piano_tutor_core::NotaMidi;
use piano_tutor_core::teclado::ConfigNomes;
use std::ops::RangeInclusive;
use std::time::Duration;

/// Espaço entre linhas da pauta da pergunta, em pixels.
const ESP_PERGUNTA: f32 = 17.0;
/// Espaço entre linhas do mapa de calor.
const ESP_MAPA: f32 = 11.0;

fn faixa_do_teclado(espelho: &EstadoEspelho) -> RangeInclusive<u8> {
    let t = espelho.teclado();
    t.nota_mais_grave()..=t.nota_mais_aguda()
}

pub fn desenhar_tela(
    ui: &mut Ui,
    l: &mut EstadoLeitura,
    espelho: &mut EstadoEspelho,
    som: &mut ServicoSom,
) {
    // O teclado do notebook toca aqui também (vale treinar, não sobe nível).
    processar_teclado_do_pc(ui, espelho);
    let agora = som.agora_ns();
    let faixa = faixa_do_teclado(espelho);
    l.atualizar(agora, &faixa);
    if l.rodando() {
        ui.ctx().request_repaint_after(Duration::from_millis(40));
    }
    // Teste cego: a tecla só acende na revelação do erro.
    match &l.fase {
        Fase::Revelando { .. } => {
            let guias = notas(&l.alvo)
                .into_iter()
                .filter_map(NotaMidi::nova)
                .collect();
            espelho.definir_guias(guias, Vec::new());
        }
        _ => espelho.limpar_guias(),
    }
    // PgUp/PgDn: nível anterior/próximo (fora da rodada); o Enter começa.
    if let Some(proximo) = tecla_de_nivel(ui) {
        l.ir_ao_nivel_vizinho(proximo);
    }
    // Enter: começa a rodada ou pula a revelação.
    if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Enter)) {
        match l.fase {
            Fase::Parado | Fase::Resumo => l.comecar(agora, &faixa, dia_de_hoje()),
            _ => l.continuar(agora, &faixa),
        }
    }
    let nomes = espelho.nomes;

    ScrollArea::vertical()
        .id_salt("leitura-vertical")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.heading("Leitura de partitura");
            ui.label(
                "Leia a nota na pauta e toque a tecla exata no teclado. O nome e a tecla só \
                 aparecem quando você erra; a nota errada volta depois de 2 ou 3 outras.",
            );
            ui.add_space(6.0);
            desenhar_controles(ui, l, agora, &faixa);
            ui.add_space(8.0);
            desenhar_pergunta(ui, l, nomes);
            if matches!(l.fase, Fase::Revelando { .. }) {
                ui.add_space(6.0);
                desenhar_teclado_embutido(ui, espelho);
            }
            if l.fase == Fase::Resumo {
                ui.add_space(8.0);
                desenhar_resumo(ui, l, nomes);
            }
            ui.add_space(14.0);
            ui.separator();
            desenhar_mapa(ui, l, nomes);
        });
}

/// PgUp/PgDn apertado neste quadro (fora de campo de texto): `Some(true)` = próximo nível,
/// `Some(false)` = anterior. Vale para Leitura e Ouvido.
pub(crate) fn tecla_de_nivel(ui: &Ui) -> Option<bool> {
    if ui.ctx().egui_wants_keyboard_input() {
        return None;
    }
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::PageUp) {
            Some(false)
        } else if i.consume_key(Modifiers::NONE, Key::PageDown) {
            Some(true)
        } else {
            None
        }
    })
}

/// Botões "Nível anterior (PgUp)" e "Próximo nível (PgDn)", ao lado do menu de níveis. Diz qual
/// foi clicado (`Some(true)` = próximo). Ficam apagados nos extremos e durante a rodada.
pub(crate) fn botoes_de_nivel(
    ui: &mut Ui,
    nivel: usize,
    total: usize,
    rodando: bool,
) -> Option<bool> {
    let mut clicado = None;
    for (proximo, texto, existe) in [
        (false, "Nível anterior (PgUp)", nivel > 0),
        (true, "Próximo nível (PgDn)", nivel + 1 < total),
    ] {
        let r = ui.add_enabled(existe && !rodando, Button::new(texto));
        let r = if rodando {
            r.on_disabled_hover_text("Pare a rodada para trocar de nível")
        } else {
            r
        };
        if r.clicked() {
            clicado = Some(proximo);
        }
    }
    clicado
}

fn desenhar_controles(ui: &mut Ui, l: &mut EstadoLeitura, agora: u64, faixa: &RangeInclusive<u8>) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Nível:");
        let mut escolhido = l.nivel;
        ComboBox::from_id_salt("leitura-nivel")
            .width(300.0)
            .selected_text(format!("{}. {}", l.nivel + 1, l.nivel_atual().nome))
            .show_ui(ui, |ui| {
                for (i, n) in NIVEIS.iter().enumerate() {
                    let marca = if i <= l.liberado { "✓" } else { "  " };
                    ui.selectable_value(
                        &mut escolhido,
                        i,
                        format!("{marca} {}. {}", i + 1, n.nome),
                    );
                }
            });
        if escolhido != l.nivel {
            l.escolher_nivel(escolhido);
        }
        if let Some(proximo) = botoes_de_nivel(ui, l.nivel, NIVEIS.len(), l.rodando()) {
            l.ir_ao_nivel_vizinho(proximo);
        }
        ui.label(
            RichText::new(format!(
                "limite {:.0} s por nota",
                f64::from(l.nivel_atual().limite_ms) / 1000.0
            ))
            .color(crate::cores::texto_suave(ui.ctx())),
        );
        ui.add_space(12.0);
        if l.rodando() {
            if ui.button("Parar").clicked() {
                l.parar();
            }
            let feitas = l.respostas.len();
            let certas = l.respostas.iter().filter(|r| r.resultado.conta()).count();
            ui.label(
                RichText::new(format!(
                    "Nota {} de {ITENS_POR_RODADA} · {certas} certas",
                    (feitas + 1).min(ITENS_POR_RODADA)
                ))
                .strong(),
            );
        } else {
            let texto = if l.fase == Fase::Resumo {
                "Próxima rodada (Enter)"
            } else {
                "Começar rodada (Enter)"
            };
            if ui.button(RichText::new(texto).strong()).clicked() {
                l.comecar(agora, faixa, dia_de_hoje());
            }
        }
    });
}

fn desenhar_pergunta(ui: &mut Ui, l: &EstadoLeitura, nomes: ConfigNomes) {
    let ctx = ui.ctx().clone();
    let tinta = ui.visuals().text_color();
    let verde = crate::cores::sucesso(&ctx);
    let vermelho = crate::cores::perigo(&ctx);
    let largura = ui.available_width().min(760.0);
    let mut desenho: Vec<NotaDesenhada> = Vec::new();
    let mut linha = String::new();
    match &l.fase {
        Fase::Pergunta { tocadas, .. } => {
            for (m, p) in &l.alvo {
                let cor = if tocadas.contains(m) { verde } else { tinta };
                desenho.push(NotaDesenhada {
                    midi: *m,
                    pauta: *p,
                    x: 0.5,
                    cor,
                    legenda: None,
                    marca: None,
                });
            }
            if l.alvo_e_repeticao {
                linha = "De novo: esta você errou há pouco.".to_owned();
            }
        }
        Fase::Acertou { .. } => {
            for (m, p) in &l.alvo {
                desenho.push(NotaDesenhada {
                    midi: *m,
                    pauta: *p,
                    x: 0.5,
                    cor: verde,
                    legenda: None,
                    marca: None,
                });
            }
            linha = match l.respostas.last().map(|r| &r.resultado) {
                Some(Resultado::Lento { ms }) => format!(
                    "Certo, mas devagar ({:.1} s): não conta para subir.",
                    *ms as f64 / 1000.0
                ),
                Some(Resultado::Acerto { ms }) => format!("Certo! {:.1} s", *ms as f64 / 1000.0),
                _ => String::new(),
            };
        }
        Fase::Revelando { tocada, .. } => {
            let certas: Vec<String> = l.alvo.iter().map(|(m, _)| nome(*m, nomes)).collect();
            for (i, (m, p)) in l.alvo.iter().enumerate() {
                desenho.push(NotaDesenhada {
                    midi: *m,
                    pauta: *p,
                    x: 0.3,
                    cor: verde,
                    legenda: None,
                    marca: (i == 0).then(|| format!("era {}", certas.join(" + "))),
                });
            }
            if natural(*tocada) {
                desenho.push(NotaDesenhada {
                    midi: *tocada,
                    pauta: Pauta::de(*tocada),
                    x: 0.7,
                    cor: vermelho,
                    legenda: None,
                    marca: Some(format!("você tocou {}", nome(*tocada, nomes))),
                });
            }
            linha = format!(
                "Era {}; você tocou {}. A tecla certa está acesa no teclado. Enter continua.",
                certas.join(" + "),
                nome(*tocada, nomes)
            );
        }
        Fase::Parado | Fase::Resumo => {}
    }
    ui.vertical_centered(|ui| {
        pauta_leitura::desenhar(ui, largura, ESP_PERGUNTA, tinta, &desenho);
    });
    let cor_linha = if matches!(l.fase, Fase::Revelando { .. }) {
        vermelho
    } else {
        tinta
    };
    ui.label(
        RichText::new(if linha.is_empty() {
            " ".to_owned()
        } else {
            linha
        })
        .size(18.0)
        .color(cor_linha),
    );
    if l.fase == Fase::Parado && l.ultimo_resumo.is_none() {
        ui.label("Escolha o nível e aperte Começar rodada. Cada rodada tem 20 notas; com 90% de acertos dentro do limite de tempo o nível seguinte é liberado.");
    }
}

fn desenhar_resumo(ui: &mut Ui, l: &EstadoLeitura, nomes: ConfigNomes) {
    let Some(r) = &l.ultimo_resumo else { return };
    let ctx = ui.ctx().clone();
    ui.group(|ui| {
        ui.label(RichText::new("Resumo da rodada").strong().size(18.0));
        ui.label(format!(
            "Aproveitamento: {}% ({} certas no tempo, {} lentas, {} erros).",
            r.aproveitamento, r.acertos, r.lentos, r.erros
        ));
        if let Some(ms) = r.media_ms {
            ui.label(format!("Tempo médio dos acertos: {:.1} s.", ms as f64 / 1000.0));
        }
        if !r.erradas.is_empty() {
            let n: Vec<String> = r.erradas.iter().map(|m| nome(*m, nomes)).collect();
            ui.label(format!("Erradas: {}.", n.join(", ")));
        }
        if r.simulada {
            ui.label(
                RichText::new("Rodada de treino: teve nota pelo teclado do notebook ou pelo mouse, então não sobe nível nem entra no histórico.")
                    .color(crate::cores::aviso(&ctx)),
            );
        } else if r.subiu {
            ui.label(
                RichText::new(format!("Nível liberado! Agora: {}. {}", l.nivel + 1, l.nivel_atual().nome))
                    .strong()
                    .color(crate::cores::sucesso(&ctx)),
            );
        } else {
            ui.label(format!("Para subir: {APROVEITAMENTO_PARA_SUBIR}% de acertos dentro do limite."));
        }
    });
}

/// Cor do mapa de calor: verde (sem erro) a vermelho (sempre erra); cinza sem dados.
fn cor_do_erro(taxa: Option<f32>, sem_dados: Color32) -> Color32 {
    let Some(t) = taxa else { return sem_dados };
    let t = t.clamp(0.0, 1.0);
    let (r, g) = if t < 0.5 {
        (60.0 + 390.0 * t, 180.0)
    } else {
        (255.0, 180.0 - 300.0 * (t - 0.5))
    };
    Color32::from_rgb(r.min(255.0) as u8, g.max(40.0) as u8, 70)
}

fn desenhar_mapa(ui: &mut Ui, l: &mut EstadoLeitura, nomes: ConfigNomes) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Mapa de erros na pauta").strong().size(16.0));
        ui.selectable_value(&mut l.mapa_de_hoje, true, "Hoje");
        ui.selectable_value(&mut l.mapa_de_hoje, false, "Acumulado");
    });
    let hoje = if l.hoje == 0 { dia_de_hoje() } else { l.hoje };
    let stats = l.historico.por_nota(l.mapa_de_hoje.then_some(hoje));
    let sem_dados = ui.visuals().weak_text_color();
    let escala: Vec<(u8, Pauta)> = FAIXA_FA
        .clone()
        .filter(|m| natural(*m) && *m < 60)
        .map(|m| (m, Pauta::Fa))
        .chain(
            FAIXA_SOL
                .clone()
                .filter(|m| natural(*m) && *m >= 60)
                .map(|m| (m, Pauta::Sol)),
        )
        .collect();
    let n = escala.len().max(2) as f32 - 1.0;
    let desenho: Vec<NotaDesenhada> = escala
        .iter()
        .enumerate()
        .map(|(i, (m, p))| {
            let c = stats.get(m);
            NotaDesenhada {
                midi: *m,
                pauta: *p,
                x: i as f32 / n,
                cor: cor_do_erro(
                    c.filter(|c| c.tentativas > 0).map(|c| c.taxa_de_erro()),
                    sem_dados,
                ),
                legenda: Some(crate::leitura::nome(*m, nomes)),
                marca: None,
            }
        })
        .collect();
    let largura = ui.available_width().max(400.0);
    let esp = (largura / (escala.len() as f32 * 2.4 + 8.0)).clamp(7.0, ESP_MAPA);
    pauta_leitura::desenhar(ui, largura, esp, ui.visuals().text_color(), &desenho);
    ui.label(
        RichText::new("Verde: acerta sempre · amarelo: erra às vezes · vermelho: erra muito · cinza: ainda sem dados.")
            .color(crate::cores::texto_suave(ui.ctx())),
    );
    // As mais lentas e as mais erradas, em texto.
    let mut piores: Vec<(u8, f32, u32)> = stats
        .iter()
        .filter(|(_, c)| c.erros > 0)
        .map(|(m, c)| (*m, c.taxa_de_erro(), c.erros))
        .collect();
    piores.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
    if !piores.is_empty() {
        let t: Vec<String> = piores
            .iter()
            .take(5)
            .map(|(m, taxa, _)| format!("{} ({:.0}%)", nome(*m, nomes), taxa * 100.0))
            .collect();
        ui.label(format!("Mais erradas: {}.", t.join(", ")));
    }
    let mut lentas: Vec<(u8, u64)> = stats
        .iter()
        .filter_map(|(m, c)| c.media_ms().map(|ms| (*m, ms)))
        .collect();
    lentas.sort_by_key(|x| std::cmp::Reverse(x.1));
    if !lentas.is_empty() {
        let t: Vec<String> = lentas
            .iter()
            .take(5)
            .map(|(m, ms)| format!("{} ({:.1} s)", nome(*m, nomes), *ms as f64 / 1000.0))
            .collect();
        ui.label(format!("Mais lentas: {}.", t.join(", ")));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::som::apoio_testes::servico;
    use bancada_casca::egui::{Context, Event, Pos2, RawInput, Rect, vec2};
    use piano_tutor_audio::RelogioManual;
    use piano_tutor_core::tempo::Relogio;
    use std::sync::Arc;

    fn quadro(
        ctx: &Context,
        l: &mut EstadoLeitura,
        espelho: &mut EstadoEspelho,
        som: &mut ServicoSom,
        tecla: Key,
    ) {
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            events: vec![Event::Key {
                key: tecla,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        ctx.run_ui(entrada, |ui| desenhar_tela(ui, l, espelho, som))
            .drop_without_applying_deltas();
    }

    #[test]
    fn pgdn_e_pgup_trocam_o_nivel_e_o_enter_comeca_a_rodada() {
        let ctx = Context::default();
        let (mut som, _motor) = servico(Arc::new(RelogioManual::novo()) as Arc<dyn Relogio>);
        let mut espelho = EstadoEspelho::novo();
        let mut l = EstadoLeitura::novo(42, 20261209);
        let mut apertar = |l: &mut EstadoLeitura, tecla| {
            quadro(&ctx, l, &mut espelho, &mut som, tecla);
        };
        apertar(&mut l, Key::PageDown);
        apertar(&mut l, Key::PageDown);
        assert_eq!(l.nivel, 2);
        apertar(&mut l, Key::PageUp);
        assert_eq!(l.nivel, 1, "PgUp volta um nível");
        assert!(!l.rodando(), "trocar de nível não começa a rodada");
        apertar(&mut l, Key::Enter);
        assert!(l.rodando(), "o Enter começa");
        apertar(&mut l, Key::PageUp);
        assert_eq!(l.nivel, 1, "durante a rodada, PgUp não troca o nível");
        assert!(l.rodando());
    }

    #[test]
    fn cor_vai_do_verde_ao_vermelho() {
        let cinza = Color32::GRAY;
        assert_eq!(cor_do_erro(None, cinza), cinza);
        let v = cor_do_erro(Some(0.0), cinza);
        let r = cor_do_erro(Some(1.0), cinza);
        assert!(v.g() > v.r(), "sem erro é verde");
        assert!(r.r() > r.g(), "erro total é vermelho");
    }
}
