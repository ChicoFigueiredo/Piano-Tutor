//! Tela Ouvido: treino de tocar de ouvido. A tela fica cinza e o teclado sem nada aceso enquanto o
//! som se repete; no acerto (pelo tempo escolhido no ribbon) e no erro a nota aparece no teclado e
//! na pauta. A lógica (níveis, pontos, fila de erros) está em [`crate::ouvido`].

use crate::espelho::EstadoEspelho;
use crate::leitura::{Pauta, dia_de_hoje, nome};
use crate::ouvido::{
    APROVEITAMENTO_PARA_SUBIR, AUDICOES_MAXIMAS, DURACAO_SOM_MS, EXIBIR_ACERTO_MAX_MS,
    EXIBIR_ACERTO_MIN_MS, EstadoOuvido, Fase, ITENS_POR_RODADA, NIVEIS, Resultado, intervalo_de,
    nome_do_intervalo, pontos_em_texto,
};
use crate::pauta_leitura::{self, NotaDesenhada};
use crate::som::ServicoSom;
use crate::tela_espelho::{desenhar_teclado_embutido, processar_teclado_do_pc};
use crate::tela_leitura::{botoes_de_nivel, tecla_de_nivel};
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

/// Distância entre as notas de um som em sequência (o intervalo), e quanto cada uma dura.
const PASSO_SEQUENCIA_MS: u64 = 700;
const DURACAO_NA_SEQUENCIA_MS: u64 = 650;

/// Toca o que a lógica pediu, no instrumento do ribbon: uma nota, ou as do intervalo em seguida.
fn tocar_pendentes(o: &mut EstadoOuvido, som: &mut ServicoSom) {
    let agora = som.agora_ns();
    for sequencia in o.sons_a_tocar() {
        let duracao = if sequencia.len() > 1 {
            DURACAO_NA_SEQUENCIA_MS
        } else {
            DURACAO_SOM_MS
        };
        for (k, m) in sequencia.iter().enumerate() {
            if let Some(n) = NotaMidi::nova(*m) {
                let inicio = agora + k as u64 * PASSO_SEQUENCIA_MS * 1_000_000;
                som.tocar_no_timbre_principal(&[n], inicio, Duration::from_millis(duracao));
            }
        }
    }
}

/// Um som em palavras: "Mi4", ou "Dó4 → Mi4 (3ª maior subindo)".
pub fn descrever(alvo: &[u8], nomes: ConfigNomes) -> String {
    match intervalo_de(alvo) {
        Some((s, sobe)) => format!(
            "{} → {} ({} {})",
            nome(alvo[0], nomes),
            nome(alvo[1], nomes),
            nome_do_intervalo(s),
            if sobe { "subindo" } else { "descendo" }
        ),
        None => alvo
            .iter()
            .map(|m| nome(*m, nomes))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// As notas de um som na pauta, lado a lado entre `x0` e `x1`.
fn notas_na_pauta(alvo: &[u8], x0: f32, x1: f32, cor: Color32) -> Vec<NotaDesenhada> {
    let n = alvo.len();
    alvo.iter()
        .enumerate()
        .map(|(i, m)| {
            let x = if n == 1 {
                (x0 + x1) / 2.0
            } else {
                x0 + (x1 - x0) * i as f32 / (n - 1) as f32
            };
            nota_na_pauta(*m, x, cor, None)
        })
        .collect()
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
    match &o.fase {
        Fase::Acertou { .. } | Fase::Revelando { .. } => {
            let guias = o.alvo.iter().filter_map(|m| NotaMidi::nova(*m)).collect();
            espelho.definir_guias(guias, Vec::new());
        }
        _ => espelho.limpar_guias(),
    }
    // PgUp/PgDn: nível anterior/próximo (fora da rodada); o Enter começa.
    if let Some(proximo) = tecla_de_nivel(ui) {
        o.ir_ao_nivel_vizinho(proximo);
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
        if let Some(proximo) = botoes_de_nivel(ui, o.nivel, NIVEIS.len(), o.rodando()) {
            o.ir_ao_nivel_vizinho(proximo);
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
        Fase::Pergunta {
            audicoes, tocadas, ..
        } => {
            let mut sub = format!(
                "Ouvindo: {}ª de {} vezes · vale {} ponto · Espaço repete agora",
                audicoes,
                AUDICOES_MAXIMAS,
                pontos_em_texto(crate::ouvido::quartos(*audicoes)),
            );
            if o.alvo.len() > 1 {
                sub = format!(
                    "Toque as {} notas na ordem ({} de {} certas) · {sub}",
                    o.alvo.len(),
                    tocadas,
                    o.alvo.len()
                );
            }
            let titulo = match (o.alvo_e_repeticao, o.alvo.len() > 1) {
                (true, _) => "De novo: este você errou há pouco",
                (false, true) => "Que intervalo é este?",
                (false, false) => "Que nota é esta?",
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
            if o.alvo.is_empty() {
                return;
            }
            let linha = match o.respostas.last().map(|r| &r.resultado) {
                Some(Resultado::Acerto {
                    quartos, audicoes, ..
                }) => format!(
                    "Certo! {} · {} ponto{} (ouviu {} vez{})",
                    descrever(&o.alvo, nomes),
                    pontos_em_texto(*quartos),
                    if *quartos == 4 { "" } else { "s" },
                    audicoes,
                    if *audicoes == 1 { "" } else { "es" },
                ),
                _ => String::new(),
            };
            let mut desenho = notas_na_pauta(&o.alvo, 0.35, 0.65, verde);
            if let Some(d) = desenho.first_mut() {
                d.marca = Some(descrever(&o.alvo, nomes));
            }
            ui.vertical_centered(|ui| {
                pauta_leitura::desenhar(ui, largura, ESP, tinta, &desenho);
            });
            ui.label(RichText::new(linha).size(18.0).color(verde));
        }
        Fase::Revelando { tocada, .. } => {
            if o.alvo.is_empty() {
                return;
            }
            let certo = descrever(&o.alvo, nomes);
            let mut desenho = notas_na_pauta(&o.alvo, 0.2, 0.5, verde);
            if let Some(d) = desenho.first_mut() {
                d.marca = Some(format!("era {certo}"));
            }
            let linha = if let Some(t) = tocada {
                desenho.push(nota_na_pauta(
                    *t,
                    0.85,
                    vermelho,
                    Some(format!("você tocou {}", nome(*t, nomes))),
                ));
                format!(
                    "Era {certo}; você tocou {}. A resposta está acesa e o som toca mais uma vez. Enter continua.",
                    nome(*t, nomes)
                )
            } else {
                format!(
                    "Era {certo}. A resposta está acesa e o som toca mais uma vez. Enter continua."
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
            let n: Vec<String> = r.erradas.iter().map(|a| descrever(a, nomes)).collect();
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
    let intervalos = o.de_intervalo();
    let titulo = if intervalos {
        "Intervalos que mais custam"
    } else {
        "Notas que mais custam"
    };
    ui.label(RichText::new(titulo).strong().size(16.0));
    let stats = if intervalos {
        o.historico_intervalos.por_nota(None)
    } else {
        o.historico.por_nota(None)
    };
    let rotulo = |k: u8| {
        if intervalos {
            nome_do_intervalo(k).to_owned()
        } else {
            nome(k, nomes)
        }
    };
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
            RichText::new("Ainda sem dados: aparecem aqui os sons que você erra ou só acerta ouvindo de novo.")
                .color(crate::cores::texto_suave(ui.ctx())),
        );
        return;
    }
    let t: Vec<String> = piores
        .iter()
        .take(6)
        .map(|(m, taxa, _)| format!("{} ({:.0}%)", rotulo(*m), taxa * 100.0))
        .collect();
    ui.label(format!("{}.", t.join(", ")));
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::som::apoio_testes::servico;
    use bancada_casca::egui::{Context, Event, Modifiers, Pos2, RawInput, Rect, vec2};
    use piano_tutor_audio::RelogioManual;
    use piano_tutor_core::tempo::Relogio;
    use std::sync::Arc;

    fn quadro(
        ctx: &Context,
        o: &mut EstadoOuvido,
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
        ctx.run_ui(entrada, |ui| desenhar_tela(ui, o, espelho, som))
            .drop_without_applying_deltas();
    }

    #[test]
    fn pgdn_e_pgup_trocam_o_nivel_e_o_enter_comeca_a_rodada() {
        let ctx = Context::default();
        let (mut som, _motor) = servico(Arc::new(RelogioManual::novo()) as Arc<dyn Relogio>);
        let mut espelho = EstadoEspelho::novo();
        let mut o = EstadoOuvido::novo(7, 20261209);
        let mut apertar = |o: &mut EstadoOuvido, tecla| {
            quadro(&ctx, o, &mut espelho, &mut som, tecla);
        };
        apertar(&mut o, Key::PageDown);
        apertar(&mut o, Key::PageDown);
        assert_eq!(o.nivel, 2);
        apertar(&mut o, Key::PageUp);
        assert_eq!(o.nivel, 1, "PgUp volta um nível");
        assert!(!o.rodando(), "trocar de nível não começa a rodada");
        apertar(&mut o, Key::Enter);
        assert!(o.rodando(), "o Enter começa");
        apertar(&mut o, Key::PageUp);
        assert_eq!(o.nivel, 1, "durante a rodada, PgUp não troca o nível");
        assert!(o.rodando());
    }
}
