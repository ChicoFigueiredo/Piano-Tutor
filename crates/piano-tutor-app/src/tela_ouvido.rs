//! Tela Ouvido: treino de tocar de ouvido. A tela fica cinza e o teclado sem nada aceso enquanto o
//! som se repete; no acerto (pelo tempo escolhido no ribbon) e no erro a nota aparece no teclado e
//! na pauta. A lógica (níveis, pontos, fila de erros) está em [`crate::ouvido`].

use crate::espelho::EstadoEspelho;
use crate::leitura::{Pauta, dia_de_hoje, nome};
use crate::ouvido::{
    APROVEITAMENTO_PARA_SUBIR, AUDICOES_MAXIMAS, DURACAO_SOM_MS, EXIBIR_ACERTO_MAX_MS,
    EXIBIR_ACERTO_MIN_MS, EstadoOuvido, Fase, ITENS_POR_RODADA, NIVEIS, Resultado, pontos_em_texto,
};
use crate::pauta_leitura::{self, NotaDesenhada};
use crate::som::ServicoSom;
use crate::tela_espelho::{desenhar_teclado_embutido, processar_teclado_do_pc};
use bancada_casca::egui::{
    Align2, Color32, ComboBox, CornerRadius, FontId, Key, RichText, ScrollArea, Sense, Slider, Ui,
    vec2,
};
use piano_tutor_core::NotaMidi;
use piano_tutor_core::teclado::ConfigNomes;
use std::ops::RangeInclusive;
use std::time::Duration;

/// Espaço entre linhas da pauta, em pixels.
const ESP: f32 = 17.0;
/// Altura do painel cinza da pergunta.
const ALTURA_PAINEL: f32 = 220.0;

fn faixa_do_teclado(espelho: &EstadoEspelho) -> RangeInclusive<u8> {
    let t = espelho.teclado();
    t.nota_mais_grave()..=t.nota_mais_aguda()
}

/// Toca o que a lógica pediu, no instrumento do ribbon.
fn tocar_pendentes(o: &mut EstadoOuvido, som: &mut ServicoSom) {
    let agora = som.agora_ns();
    for m in o.sons_a_tocar() {
        if let Some(n) = NotaMidi::nova(m) {
            som.tocar_no_timbre_principal(&[n], agora, Duration::from_millis(DURACAO_SOM_MS));
        }
    }
}

pub fn desenhar_tela(
    ui: &mut Ui,
    o: &mut EstadoOuvido,
    espelho: &mut EstadoEspelho,
    som: &mut ServicoSom,
) {
    processar_teclado_do_pc(ui, espelho);
    let agora = som.agora_ns();
    let faixa = faixa_do_teclado(espelho);
    o.atualizar(agora, &faixa);
    if o.rodando() {
        ui.ctx().request_repaint_after(Duration::from_millis(40));
    }
    // Sem indicadores: a tecla só acende no acerto e na revelação.
    match (&o.fase, o.alvo) {
        (Fase::Acertou { .. } | Fase::Revelando { .. }, Some(m)) => {
            espelho.definir_guias(NotaMidi::nova(m).into_iter().collect(), Vec::new());
        }
        _ => espelho.limpar_guias(),
    }
    if !ui.ctx().egui_wants_keyboard_input() {
        if ui.input(|i| i.key_pressed(Key::Enter)) {
            match o.fase {
                Fase::Parado | Fase::Resumo => o.comecar(agora, &faixa, dia_de_hoje()),
                _ => o.continuar(agora, &faixa),
            }
        }
        if ui.input(|i| i.key_pressed(Key::Space)) {
            o.repetir_agora(agora);
        }
    }
    let nomes = espelho.nomes;

    ScrollArea::vertical()
        .id_salt("ouvido-vertical")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.heading("Tocar de ouvido");
            ui.label(
                "O computador toca uma nota; toque no teclado a nota que ouviu. Responda antes da \
                 primeira repetição e ganha 1 ponto; depois de ouvir 2 vezes, ¾; depois de 3, ½. \
                 Na 4ª a resposta aparece. Errou, ela aparece na hora e volta depois de 2 ou 3 outras.",
            );
            ui.add_space(6.0);
            desenhar_controles(ui, o, agora, &faixa);
            ui.add_space(8.0);
            desenhar_pergunta(ui, o, nomes);
            if matches!(o.fase, Fase::Acertou { .. } | Fase::Revelando { .. }) {
                ui.add_space(6.0);
                desenhar_teclado_embutido(ui, espelho);
            }
            if o.fase == Fase::Resumo {
                ui.add_space(8.0);
                desenhar_resumo(ui, o, nomes);
            }
            ui.add_space(14.0);
            ui.separator();
            desenhar_mais_erradas(ui, o, nomes);
        });
    tocar_pendentes(o, som);
}

fn desenhar_controles(ui: &mut Ui, o: &mut EstadoOuvido, agora: u64, faixa: &RangeInclusive<u8>) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Nível:");
        let mut escolhido = o.nivel;
        ComboBox::from_id_salt("ouvido-nivel")
            .width(320.0)
            .selected_text(format!("{}. {}", o.nivel + 1, o.nivel_atual().nome))
            .show_ui(ui, |ui| {
                for (i, n) in NIVEIS.iter().enumerate() {
                    let marca = if i <= o.liberado { "✓" } else { "  " };
                    ui.selectable_value(
                        &mut escolhido,
                        i,
                        format!("{marca} {}. {}", i + 1, n.nome),
                    );
                }
            });
        if escolhido != o.nivel {
            o.escolher_nivel(escolhido);
        }
        let n = o.nivel_atual();
        ui.label(
            RichText::new(format!(
                "repete a cada {:.0} s · {}",
                f64::from(n.intervalo_ms) / 1000.0,
                if n.oitava_exata {
                    "oitava certa"
                } else {
                    "qualquer oitava"
                }
            ))
            .color(crate::cores::texto_suave(ui.ctx())),
        );
        ui.add_space(12.0);
        if o.rodando() {
            if ui.button("Parar").clicked() {
                o.parar();
            }
            if n.referencia && ui.button("Ouvir o Dó").clicked() {
                o.ouvir_referencia();
            }
            let feitas = o.respostas.len();
            let quartos: u32 = o
                .respostas
                .iter()
                .map(|r| u32::from(r.resultado.quartos()))
                .sum();
            ui.label(
                RichText::new(format!(
                    "Som {} de {ITENS_POR_RODADA} · {:.2} pontos",
                    (feitas + 1).min(ITENS_POR_RODADA),
                    f64::from(quartos) / 4.0
                ))
                .strong(),
            );
        } else {
            let texto = if o.fase == Fase::Resumo {
                "Próxima rodada (Enter)"
            } else {
                "Começar rodada (Enter)"
            };
            if ui.button(RichText::new(texto).strong()).clicked() {
                o.comecar(agora, faixa, dia_de_hoje());
            }
        }
    });
}

/// O ajuste do ribbon (aba contextual Ouvido): por quanto tempo o acerto fica à mostra.
pub fn desenhar_controle_ribbon(ui: &mut Ui, o: &mut EstadoOuvido, compacto: bool) {
    let mut s = f64::from(o.exibir_acerto_ms) / 1000.0;
    let corpo = |ui: &mut Ui, s: &mut f64| {
        ui.label("Mostrar o acerto por");
        ui.add(
            Slider::new(
                s,
                f64::from(EXIBIR_ACERTO_MIN_MS) / 1000.0..=f64::from(EXIBIR_ACERTO_MAX_MS) / 1000.0,
            )
            .step_by(0.5)
            .suffix(" s"),
        )
        .on_hover_text("Tempo que a nota certa fica no teclado e na pauta depois de um acerto, para associar o som à posição na pauta");
    };
    if compacto {
        ui.horizontal(|ui| corpo(ui, &mut s));
    } else {
        ui.vertical(|ui| corpo(ui, &mut s));
    }
    o.definir_exibir_acerto((s * 1000.0).round() as u32);
}

fn painel_cinza(ui: &mut Ui, largura: f32, titulo: &str, sub: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(largura, ALTURA_PAINEL), Sense::hover());
    let p = ui.painter_at(rect);
    let escuro = ui.visuals().dark_mode;
    let fundo = if escuro {
        Color32::from_gray(70)
    } else {
        Color32::from_gray(185)
    };
    let tinta = if escuro {
        Color32::from_gray(225)
    } else {
        Color32::from_gray(40)
    };
    p.rect_filled(rect, CornerRadius::same(10), fundo);
    p.text(
        rect.center() - vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        titulo,
        FontId::proportional(30.0),
        tinta,
    );
    p.text(
        rect.center() + vec2(0.0, 26.0),
        Align2::CENTER_CENTER,
        sub,
        FontId::proportional(16.0),
        tinta,
    );
}

fn nota_na_pauta(m: u8, x: f32, cor: Color32, marca: Option<String>) -> NotaDesenhada {
    NotaDesenhada {
        midi: m,
        pauta: Pauta::de(m),
        x,
        cor,
        legenda: None,
        marca,
    }
}

fn desenhar_pergunta(ui: &mut Ui, o: &EstadoOuvido, nomes: ConfigNomes) {
    let ctx = ui.ctx().clone();
    let tinta = ui.visuals().text_color();
    let verde = crate::cores::sucesso(&ctx);
    let vermelho = crate::cores::perigo(&ctx);
    let largura = ui.available_width().min(760.0);
    let intervalo_s = f64::from(o.nivel_atual().intervalo_ms) / 1000.0;
    match &o.fase {
        Fase::Referencia { .. } => {
            ui.vertical_centered(|ui| {
                painel_cinza(
                    ui,
                    largura,
                    "Este é o Dó central",
                    "Guarde este som: compare as próximas notas com ele.",
                );
            });
        }
        Fase::Pergunta { audicoes, .. } => {
            let sub = format!(
                "Ouvindo: {}ª de {} vezes · vale {} ponto · Espaço repete agora",
                audicoes,
                AUDICOES_MAXIMAS,
                pontos_em_texto(crate::ouvido::quartos(*audicoes)),
            );
            let titulo = if o.alvo_e_repeticao {
                "De novo: esta você errou há pouco"
            } else {
                "Que nota é esta?"
            };
            ui.vertical_centered(|ui| painel_cinza(ui, largura, titulo, &sub));
            ui.label(
                RichText::new(format!(
                    "O som se repete a cada {intervalo_s:.0} s até você responder."
                ))
                .color(crate::cores::texto_suave(&ctx)),
            );
        }
        Fase::Pausa { .. } => {
            ui.vertical_centered(|ui| painel_cinza(ui, largura, " ", "Próximo som…"));
        }
        Fase::Acertou { .. } => {
            let Some(m) = o.alvo else { return };
            let linha = match o.respostas.last().map(|r| &r.resultado) {
                Some(Resultado::Acerto {
                    quartos, audicoes, ..
                }) => format!(
                    "Certo! {} · {} ponto{} (ouviu {} vez{})",
                    nome(m, nomes),
                    pontos_em_texto(*quartos),
                    if *quartos == 4 { "" } else { "s" },
                    audicoes,
                    if *audicoes == 1 { "" } else { "es" },
                ),
                _ => String::new(),
            };
            ui.vertical_centered(|ui| {
                pauta_leitura::desenhar(
                    ui,
                    largura,
                    ESP,
                    tinta,
                    &[nota_na_pauta(m, 0.5, verde, Some(nome(m, nomes)))],
                );
            });
            ui.label(RichText::new(linha).size(18.0).color(verde));
        }
        Fase::Revelando { tocada, .. } => {
            let Some(m) = o.alvo else { return };
            let mut desenho = vec![nota_na_pauta(
                m,
                0.3,
                verde,
                Some(format!("era {}", nome(m, nomes))),
            )];
            let linha = if let Some(t) = tocada {
                desenho.push(nota_na_pauta(
                    *t,
                    0.7,
                    vermelho,
                    Some(format!("você tocou {}", nome(*t, nomes))),
                ));
                format!(
                    "Era {}; você tocou {}. A tecla certa está acesa e o som toca mais uma vez. Enter continua.",
                    nome(m, nomes),
                    nome(*t, nomes)
                )
            } else {
                format!(
                    "Era {}. A tecla certa está acesa e o som toca mais uma vez. Enter continua.",
                    nome(m, nomes)
                )
            };
            ui.vertical_centered(|ui| {
                pauta_leitura::desenhar(ui, largura, ESP, tinta, &desenho);
            });
            ui.label(RichText::new(linha).size(18.0).color(vermelho));
        }
        Fase::Parado => {
            ui.vertical_centered(|ui| {
                painel_cinza(
                    ui,
                    largura,
                    "Pronto para ouvir?",
                    "Aperte Começar rodada (Enter).",
                );
            });
            if o.ultimo_resumo.is_none() {
                ui.label(format!(
                    "Cada rodada tem {ITENS_POR_RODADA} sons e começa pelo Dó central de referência. \
                     Com {APROVEITAMENTO_PARA_SUBIR}% dos pontos o nível seguinte é liberado. O \
                     ajuste de quanto tempo o acerto fica à mostra está na aba Ouvido do ribbon."
                ));
            }
        }
        Fase::Resumo => {}
    }
}

fn desenhar_resumo(ui: &mut Ui, o: &EstadoOuvido, nomes: ConfigNomes) {
    let Some(r) = &o.ultimo_resumo else { return };
    let ctx = ui.ctx().clone();
    ui.group(|ui| {
        ui.label(RichText::new("Resumo da rodada").strong().size(18.0));
        ui.label(format!(
            "Aproveitamento: {}% ({:.2} de {} pontos).",
            r.aproveitamento,
            f64::from(r.quartos) / 4.0,
            r.maximo / 4
        ));
        ui.label(format!(
            "De primeira: {} · com ¾: {} · com ½: {} · erros: {} · sem resposta: {}.",
            r.de_primeira, r.tres_quartos, r.meio, r.erros, r.esgotados
        ));
        if !r.erradas.is_empty() {
            let n: Vec<String> = r.erradas.iter().map(|m| nome(*m, nomes)).collect();
            ui.label(format!("Para treinar: {}.", n.join(", ")));
        }
        if r.simulada {
            ui.label(
                RichText::new("Rodada de treino: teve nota pelo teclado do notebook ou pelo mouse, então não sobe nível nem entra no histórico.")
                    .color(crate::cores::aviso(&ctx)),
            );
        } else if r.subiu {
            ui.label(
                RichText::new(format!(
                    "Nível liberado! Agora: {}. {}",
                    o.nivel + 1,
                    o.nivel_atual().nome
                ))
                .strong()
                .color(crate::cores::sucesso(&ctx)),
            );
        } else {
            ui.label(format!(
                "Para subir: {APROVEITAMENTO_PARA_SUBIR}% dos pontos possíveis."
            ));
        }
    });
}

fn desenhar_mais_erradas(ui: &mut Ui, o: &EstadoOuvido, nomes: ConfigNomes) {
    ui.label(RichText::new("Notas que mais custam").strong().size(16.0));
    let stats = o.historico.por_nota(None);
    let mut piores: Vec<(u8, f32, u32)> = stats
        .iter()
        .filter(|(_, c)| c.erros + c.lentos > 0)
        .map(|(m, c)| {
            let t = c.tentativas.max(1) as f32;
            (
                *m,
                (c.erros as f32 + 0.5 * c.lentos as f32) / t,
                c.tentativas,
            )
        })
        .collect();
    piores.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
    if piores.is_empty() {
        ui.label(
            RichText::new("Ainda sem dados: aparecem aqui as notas que você erra ou só acerta ouvindo de novo.")
                .color(crate::cores::texto_suave(ui.ctx())),
        );
        return;
    }
    let t: Vec<String> = piores
        .iter()
        .take(6)
        .map(|(m, taxa, _)| format!("{} ({:.0}%)", nome(*m, nomes), taxa * 100.0))
        .collect();
    ui.label(format!("{}.", t.join(", ")));
}
