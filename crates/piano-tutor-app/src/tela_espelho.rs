//! Tela Espelho (F02, #34): desenha as 61 teclas, o painel "nota atual" e liga o mouse e o
//! teclado do PC ao [`EstadoEspelho`] como fonte de **simulação**.
//!
//! O desenho das teclas é do componente [`crate::teclado_visual`]; esta tela cuida do mouse, do
//! teclado do PC e das opções. Acessibilidade: a cor nunca é o único sinal. Tecla ligada afunda,
//! ganha contorno grosso e uma marca de forma própria (círculo na branca, losango na preta).

use crate::espelho::{
    BASE_PC_INICIAL, EstadoEspelho, MAPA_PC, ResumoDesenho, ZOOM_MAX, ZOOM_MIN, geometria,
    texto_frequencia,
};
use crate::roda_bend::{BEND_MAX, PONTOS_POR_ENTALHE, UNIDADES_POR_SEMITOM, texto_bend};
use crate::teclado_visual::{
    EstiloTeclado, Rotulos, area_das_teclas, fase_do_pulso, largura_branca_ajustada,
    pintar_teclado, tamanho_do_teclado, tecla_no_ponto,
};
use bancada_casca::egui::containers::scroll_area;
use bancada_casca::egui::{
    self, CornerRadius, Event, Frame, Key, Margin, RichText, ScrollArea, Sense, Slider, Stroke, Ui,
};
use piano_tutor_core::NotaMidi;
use piano_tutor_core::teclado::{Acidente, ConfigNomes, ConvencaoOitava, Idioma, rotulo};
use piano_tutor_core::teoria::{descrever_intervalo, identificar_acorde};
use std::time::Duration;

pub use crate::teclado_visual::{LARGURA_BRANCA_BASE_PX, retangulo_da_tecla};

/// Desenha a tela inteira (título, avisos, opções, teclado e painel).
pub fn desenhar_tela(ui: &mut Ui, e: &mut EstadoEspelho) {
    processar_teclado_do_pc(ui, e);

    ScrollArea::vertical()
        .id_salt("espelho-vertical")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let aviso_visivel = desenhar_avisos(ui, e);
            ui.add_space(6.0);
            desenhar_opcoes(ui, e);
            ui.add_space(8.0);
            desenhar_teclado(ui, e, aviso_visivel);
            ui.add_space(8.0);
            desenhar_painel(ui, e);
        });
    desenhar_ajuda(ui.ctx(), e);
}

// ---------------------------------------------------------------------------------------------
// Entrada do teclado do PC
// ---------------------------------------------------------------------------------------------

pub(crate) fn processar_teclado_do_pc(ui: &Ui, e: &mut EstadoEspelho) {
    let quadro = ui.ctx().cumulative_pass_nr();
    if e.quadro_pc_lido == Some(quadro) {
        return; // já lido neste quadro (o teclado aparece mais de uma vez na tela)
    }
    e.quadro_pc_lido = Some(quadro);
    let focada = ui.input(|i| i.focused);
    if !focada {
        // Janela sem foco não recebe o "solta": soltar aqui evita nota presa.
        e.liberar_simulacao();
        return;
    }
    let digitando = ui.ctx().egui_wants_keyboard_input();
    let eventos = ui.input(|i| i.events.clone());
    for ev in eventos {
        let Event::Key {
            key,
            pressed,
            repeat,
            modifiers,
            ..
        } = ev
        else {
            continue;
        };
        let sem_modificador = !modifiers.command && !modifiers.alt && !modifiers.ctrl;
        if !pressed {
            e.pc_soltou(key); // soltar é sempre tratado, mesmo com modificador ou texto
        } else if repeat {
            // Repetição automática não toca de novo nem alterna a ajuda.
        } else if key == Key::F1 && sem_modificador {
            // F1 sozinho: ajuda do teclado do PC (Ctrl+F1 continua com o Ribbon).
            e.ajuda_aberta = !e.ajuda_aberta;
        } else if key == Key::Escape && e.ajuda_aberta {
            e.ajuda_aberta = false;
        } else if !digitando && sem_modificador {
            e.pc_apertou(key);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Avisos e opções
// ---------------------------------------------------------------------------------------------

/// Desenha os avisos e diz se o de simulação apareceu.
fn desenhar_avisos(ui: &mut Ui, e: &mut EstadoEspelho) -> bool {
    let mut simulacao = false;
    if let Some(aviso) = e.aviso_simulacao() {
        simulacao = true;
        Frame::new()
            .fill(crate::cores::aviso_sutil(ui.ctx()))
            .stroke(Stroke::new(3.0, crate::cores::aviso(ui.ctx())))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(aviso)
                        .strong()
                        .size(18.0)
                        .color(crate::cores::texto(ui.ctx())),
                );
                ui.label(
                    RichText::new(
                        "Os eventos vêm do mouse e do teclado do PC, não de um dispositivo MIDI.",
                    )
                    .color(crate::cores::texto(ui.ctx())),
                );
            });
    }
    if let Some(aviso) = e.aviso_faixa() {
        ui.add_space(4.0);
        Frame::new()
            .stroke(Stroke::new(1.5, crate::cores::aviso(ui.ctx())))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.label(RichText::new(aviso).color(crate::cores::aviso(ui.ctx())));
            });
    }
    if simulacao {
        ui.add_space(4.0);
        desenhar_linha_do_pc(ui, e);
    }
    if let Some(erro) = e.erro().map(str::to_owned) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(erro).color(crate::cores::aviso(ui.ctx())));
            if simulacao && e.base_pc() != BASE_PC_INICIAL && botao_voltar(ui) {
                e.resetar_oitava_pc();
            }
        });
    }
    simulacao
}

fn botao_voltar(ui: &mut Ui) -> bool {
    ui.button("Voltar ao Dó central (0)")
        .on_hover_text("A fileira A S D F… volta a começar no Dó central (MIDI 60)")
        .clicked()
}

/// Onde o teclado do PC está tocando agora, e como mudar. Fora da faixa, vira aviso com reset.
fn desenhar_linha_do_pc(ui: &mut Ui, e: &mut EstadoEspelho) {
    let base = NotaMidi::nova(e.base_pc()).map(|n| rotulo(n, e.nomes));
    let dos = e.dos_da_faixa().len();
    let central = e
        .numero_do_do_central()
        .map(|c| format!(" · {c} = Dó central"))
        .unwrap_or_default();
    let posicao = e
        .numero_da_oitava_pc()
        .map(|i| format!(" (oitava {i} de {dos})"))
        .unwrap_or_default();
    let texto = format!(
        "Teclado do notebook: a tecla A toca {}{posicao}. Z/X descem/sobem a oitava · \
         1–{dos} escolhem o Dó{central} · 0 volta ao Dó central · F1 ajuda",
        base.unwrap_or_else(|| "?".into()),
    );
    ui.horizontal_wrapped(|ui| {
        if e.oitava_pc_fora_da_faixa() {
            ui.label(
                RichText::new(format!(
                    "Nenhuma tecla do notebook alcança o teclado nesta oitava. {texto}"
                ))
                .color(crate::cores::aviso(ui.ctx())),
            );
            if botao_voltar(ui) {
                e.resetar_oitava_pc();
            }
        } else {
            ui.label(RichText::new(texto).weak());
        }
        if ui.small_button("Ajuda (F1)").clicked() {
            e.ajuda_aberta = true;
        }
    });
}

/// Janela de ajuda do teclado do PC (F1): mapa das teclas, oitavas, reset e faixa MIDI.
fn desenhar_ajuda(ctx: &egui::Context, e: &mut EstadoEspelho) {
    if !e.ajuda_aberta {
        return;
    }
    let mut aberta = true;
    let mut resetar = false;
    egui::Window::new("Ajuda do teclado do notebook (F1)")
        .open(&mut aberta)
        .collapsible(false)
        .resizable(false)
        .default_width(520.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(
                "No modo simulação, o teclado do notebook toca como um piano. \
                 A fileira do meio são as teclas brancas; a de cima, as pretas.",
            );
            ui.add_space(6.0);
            egui::Grid::new("ajuda-mapa-pc")
                .striped(true)
                .spacing(egui::vec2(10.0, 4.0))
                .show(ui, |ui| {
                    ui.strong("Tecla");
                    ui.strong("Toca agora");
                    ui.strong("Tecla");
                    ui.strong("Toca agora");
                    ui.end_row();
                    for par in MAPA_PC.chunks(2) {
                        for (tecla, _, letra) in par {
                            ui.monospace(*letra);
                            let nome = e
                                .nota_da_tecla_pc(*tecla)
                                .map(|n| format!("{} (MIDI {})", rotulo(n, e.nomes), n.numero()))
                                .unwrap_or_else(|| "—".into());
                            ui.label(nome);
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            let dos = e.dos_da_faixa();
            let lista = dos
                .iter()
                .enumerate()
                .filter_map(|(i, d)| {
                    NotaMidi::nova(*d).map(|n| format!("{} = {}", i + 1, rotulo(n, e.nomes)))
                })
                .collect::<Vec<_>>()
                .join(" · ");
            ui.label(RichText::new("Mudar de oitava").strong());
            ui.label("Z desce e X sobe uma oitava (param no limite do teclado da tela).");
            ui.label(format!(
                "Números escolhem em qual Dó a tecla A começa: {lista}."
            ));
            ui.label("0 volta ao Dó central (MIDI 60).");
            ui.add_space(6.0);
            let t = e.teclado();
            ui.label(RichText::new("Faixa").strong());
            ui.label(format!(
                "O teclado da tela vai do MIDI {} ao {}. Nota fora disso aparece como \
                 \"fora da faixa\" e não soa.",
                t.nota_mais_grave(),
                t.nota_mais_aguda()
            ));
            ui.add_space(6.0);
            ui.label(RichText::new("Quando não toca").strong());
            ui.label(
                "Com Ctrl ou Alt apertados as teclas não tocam. Se um campo de texto \
                 estiver com o cursor (por exemplo, a busca de instrumento aberta), as letras \
                 vão para o campo: clique no teclado da tela ou aperte Esc.",
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Voltar ao Dó central").clicked() {
                    resetar = true;
                }
                ui.label(RichText::new("F1 ou Esc fecha esta ajuda.").weak());
            });
        });
    if resetar {
        e.resetar_oitava_pc();
    }
    if !aberta {
        e.ajuda_aberta = false;
    }
}

fn desenhar_opcoes(ui: &mut Ui, e: &mut EstadoEspelho) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Nomes:");
        ui.selectable_value(&mut e.nomes.idioma, Idioma::PtBr, "PT-BR (Dó, Ré…)");
        ui.selectable_value(
            &mut e.nomes.idioma,
            Idioma::Internacional,
            "Internacional (C, D…)",
        );
        ui.separator();
        ui.label("Acidentes:");
        ui.selectable_value(&mut e.nomes.acidente, Acidente::Sustenido, "Sustenidos (#)");
        ui.selectable_value(&mut e.nomes.acidente, Acidente::Bemol, "Bemóis (b)");
        ui.separator();
        ui.label("Oitava do Dó central:");
        ui.selectable_value(&mut e.nomes.convencao, ConvencaoOitava::Do4, "C4 (MIDI 60)");
        ui.selectable_value(&mut e.nomes.convencao, ConvencaoOitava::Do3, "C3 (MIDI 60)");
    });
    let mut opcoes = e.opcoes_tela;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().slider_width = 160.0;
        ui.add_enabled_ui(!opcoes.ajustar_a_largura, |ui| {
            let mut zoom = e.zoom();
            let r = ui.add(Slider::new(&mut zoom, ZOOM_MIN..=ZOOM_MAX).text("Zoom"));
            if r.changed() {
                e.definir_zoom(zoom);
            }
            if ui.button("Zoom 100%").clicked() {
                e.definir_zoom(1.0);
            }
        });
        ui.checkbox(&mut opcoes.ajustar_a_largura, "Ajustar à largura");
        ui.separator();
        ui.label("Nomes nas teclas:");
        ui.selectable_value(&mut opcoes.rotulos, Rotulos::SoGuias, "Só guias");
        ui.selectable_value(&mut opcoes.rotulos, Rotulos::SoDo, "Dós");
        ui.selectable_value(&mut opcoes.rotulos, Rotulos::Todas, "Todas");
        ui.selectable_value(&mut opcoes.rotulos, Rotulos::Nenhum, "Nenhum");
        ui.checkbox(&mut opcoes.pulso, "Pulso da guia");
    });
    e.opcoes_tela = opcoes;
}

// ---------------------------------------------------------------------------------------------
// Teclado
// ---------------------------------------------------------------------------------------------

/// O teclado (mouse e teclado do notebook inclusos), para outras telas (Acordes, Exercícios,
/// Cursos, Player de Aula). As letras desenhadas nas teclas tocam aqui também; F1 abre a ajuda.
pub fn desenhar_teclado_embutido(ui: &mut Ui, e: &mut EstadoEspelho) {
    processar_teclado_do_pc(ui, e);
    let aviso = e.aviso_simulacao().is_some();
    desenhar_teclado(ui, e, aviso);
    desenhar_ajuda(ui.ctx(), e);
}
/// Preferências visuais do teclado, guardadas na memória temporária do egui (valem para todas
/// as telas que desenham o teclado).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesVisuais {
    pub ajustar_a_largura: bool,
    pub rotulos: Rotulos,
    pub pulso: bool,
}

impl Default for OpcoesVisuais {
    fn default() -> Self {
        Self {
            ajustar_a_largura: false,
            rotulos: Rotulos::SoGuias,
            pulso: true,
        }
    }
}

fn desenhar_teclado(ui: &mut Ui, e: &mut EstadoEspelho, aviso_simulacao_visivel: bool) {
    let geo = geometria(e.teclado());
    let opcoes = e.opcoes_tela;
    let mut estilo = EstiloTeclado::para_visuals(ui.visuals());
    estilo.divisao = e.divisao;
    estilo.rotulos = opcoes.rotulos;
    estilo.ajustar_a_largura = opcoes.ajustar_a_largura;
    if !e.guias.is_empty() && opcoes.pulso {
        let t = ui.input(|i| i.time);
        estilo.pulso = Some(fase_do_pulso(t));
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    } else if !opcoes.pulso {
        estilo.pulso = None;
    }

    if estilo.ajustar_a_largura {
        let w = largura_branca_ajustada(e, ui.available_width());
        e.definir_zoom(w / LARGURA_BRANCA_BASE_PX);
    }
    let w = LARGURA_BRANCA_BASE_PX * e.zoom();
    let tamanho = tamanho_do_teclado(e, w);

    ScrollArea::horizontal()
        .scroll_source(
            scroll_area::ScrollSource::SCROLL_BAR | scroll_area::ScrollSource::MOUSE_WHEEL,
        )
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let (rect, resposta) = ui.allocate_exact_size(tamanho, Sense::click_and_drag());
            let area = area_das_teclas(rect, w);
            girar_roda_bend(ui, e, rect);

            // Mouse: só vale se o botão foi apertado sobre o teclado e segue apertado.
            let alvo = if resposta.is_pointer_button_down_on() {
                ui.input(|i| i.pointer.interact_pos())
                    .and_then(|p| tecla_no_ponto(&geo, area, w, p))
            } else {
                None
            };
            e.atualizar_mouse(alvo);

            let destacadas: Vec<usize> = e.teclas().indices_ligados().collect();
            if ui.is_rect_visible(rect) {
                pintar_teclado(ui.painter(), area, w, e, &estilo);
            }
            e.ultimo_desenho = Some(ResumoDesenho {
                area_teclas: area,
                largura_branca: w,
                destacadas,
                desenhadas: geo.len(),
                aviso_simulacao_visivel,
            });
        });
    desenhar_indicador_bend(ui, e);
}

/// Roda do mouse sobre o teclado = roda de pitch bend (para cima sobe a afinação). A rolagem
/// vertical é consumida aqui, então nem a rolagem horizontal do teclado nem a da página a
/// recebem; Shift + roda (rolagem horizontal) continua movendo o teclado ampliado.
fn girar_roda_bend(ui: &Ui, e: &mut EstadoEspelho, rect: egui::Rect) {
    if !ui.rect_contains_pointer(rect) {
        return;
    }
    let dy = ui.input(|i| i.smooth_scroll_delta.y);
    if dy == 0.0 {
        return;
    }
    let agora = ui.input(|i| i.time);
    e.roda_bend.girar(dy / PONTOS_POR_ENTALHE, agora);
    ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
    ui.ctx().request_repaint();
}

/// Indicador discreto do bend: texto pequeno e uma barra fina com o marcador do centro.
fn desenhar_indicador_bend(ui: &mut Ui, e: &EstadoEspelho) {
    let (fracao, fisico) = e.bend_exibido();
    let ativo = fracao != 0.0;
    let semitons = fracao * BEND_MAX / UNIDADES_POR_SEMITOM;
    ui.horizontal(|ui| {
        let rotulo = if fisico {
            format!("{} (teclado)", texto_bend(semitons))
        } else {
            texto_bend(semitons)
        };
        let texto = RichText::new(rotulo).small();
        let texto = if ativo { texto.strong() } else { texto.weak() };
        let resposta = ui.label(texto);
        let (barra, _) = ui.allocate_exact_size(egui::vec2(96.0, 8.0), Sense::hover());
        let cor = ui.visuals().widgets.noninteractive.fg_stroke.color;
        let p = ui.painter();
        let meio = barra.center();
        p.rect_filled(
            barra.shrink2(egui::vec2(0.0, 3.0)),
            2.0,
            cor.gamma_multiply(0.18),
        );
        let ponta = meio.x + fracao * barra.width() * 0.5;
        let cheio = egui::Rect::from_two_pos(
            egui::pos2(meio.x, barra.top() + 2.0),
            egui::pos2(ponta, barra.bottom() - 2.0),
        );
        p.rect_filled(cheio, 1.0, crate::cores::aviso(ui.ctx()));
        p.line_segment(
            [
                egui::pos2(meio.x, barra.top()),
                egui::pos2(meio.x, barra.bottom()),
            ],
            Stroke::new(1.0, cor.gamma_multiply(0.7)),
        );
        resposta.on_hover_text(
            "Role a roda do mouse sobre o teclado para curvar a afinação (±2 semitons), \
             como a roda de pitch bend. Ela volta ao centro sozinha. A roda de pitch do \
             teclado físico também aparece aqui. Shift + roda move o \
             teclado quando ele está ampliado.",
        );
    });
    if ativo {
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
}

/// O egui embutido não tem os glifos ♯ e ♭ (aparecem como quadrado): na tela vão como `#` e
/// `b`. O núcleo continua com ♯ e ♭.
pub fn texto_tela(s: &str) -> String {
    s.replace('♯', "#").replace('♭', "b")
}

pub(crate) fn rotulo_tela(nota: NotaMidi, nomes: ConfigNomes) -> String {
    texto_tela(&rotulo(nota, nomes))
}

// ---------------------------------------------------------------------------------------------
// Painel "nota atual"
// ---------------------------------------------------------------------------------------------

fn desenhar_painel(ui: &mut Ui, e: &EstadoEspelho) {
    ui.group(|ui| {
        ui.label(RichText::new("Nota atual").strong());
        match e.nota_atual() {
            None => {
                ui.label("Nenhuma nota ainda. Clique numa tecla ou use A S D F G H J K L no teclado do PC.");
            }
            Some(i) => {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(texto_tela(&i.rotulo)).size(34.0).strong());
                        ui.label(if i.pressionada {
                            "pressionada"
                        } else {
                            "solta (última nota tocada)"
                        });
                    });
                    ui.add_space(16.0);
                    egui::Grid::new("nota-atual").num_columns(4).show(ui, |ui| {
                        ui.label("Nome");
                        ui.label(format!(
                            "{} (PT-BR) · {} (internacional)",
                            texto_tela(i.nome_pt),
                            texto_tela(i.nome_internacional)
                        ));
                        ui.label("Número MIDI");
                        ui.label(i.midi.to_string());
                        ui.end_row();
                        ui.label("Oitava");
                        ui.label(format!("{} ({})", i.oitava, convencao_texto(e.nomes)));
                        ui.label("Frequência");
                        ui.label(format!(
                            "{} (Lá4 = 440 Hz)",
                            texto_frequencia(i.frequencia_hz)
                        ));
                        ui.end_row();
                    });
                });
            }
        }
        let ativas: Vec<String> = e.rotulos_ativos().iter().map(|r| texto_tela(r)).collect();
        ui.add_space(4.0);
        if let Some(t) = descrever_ligadas(e) {
            ui.label(RichText::new(t).strong().size(18.0));
        }
        if ativas.is_empty() {
            ui.label("Teclas ligadas: nenhuma");
        } else {
            ui.label(format!(
                "Teclas ligadas ({}): {}",
                ativas.len(),
                ativas.join("  ")
            ));
        }
    });
    ui.add_space(6.0);
    ui.label(format!(
        "Mouse: clique ou arraste sobre as teclas. Teclado do PC: A S D F G H J K L ; tocam as brancas, \
         W E T Y U O P as pretas; Z e X descem e sobem a oitava (Dó da base: MIDI {}).",
        e.base_pc()
    ));
}

/// "O que toquei?": acorde (com inversão) ou intervalo das teclas ligadas.
pub fn descrever_ligadas(e: &EstadoEspelho) -> Option<String> {
    let notas: Vec<NotaMidi> = e.teclas().notas_ligadas().collect();
    match notas.len() {
        0 | 1 => None,
        2 => {
            let a = identificar_acorde(&notas);
            let iv = descrever_intervalo(notas[0], notas[1]);
            Some(match a {
                Some(a) => format!("Intervalo: {iv} ({})", a.cifra()),
                None => format!("Intervalo: {iv}"),
            })
        }
        _ => Some(match identificar_acorde(&notas) {
            Some(a) => format!(
                "Acorde: {} ({}, {})",
                a.cifra(),
                a.nome(),
                a.texto_inversao()
            ),
            None => "Acorde: sem nome reconhecido".to_owned(),
        }),
    }
}

fn convencao_texto(n: ConfigNomes) -> &'static str {
    match n.convencao {
        ConvencaoOitava::Do4 => "convenção C4 = MIDI 60",
        ConvencaoOitava::Do3 => "convenção C3 = MIDI 60",
    }
}

#[cfg(test)]
mod testes {
    //! Testes "sem janela" da tela: desenho num `egui::Context` com entrada sintética.
    use super::*;
    use crate::espelho::AVISO_SIMULACAO;
    use bancada_casca::egui::{Context, Key, Modifiers, PointerButton, RawInput};
    use bancada_casca::egui::{Pos2, Rect, vec2};
    use piano_tutor_core::teclado::CorTecla;

    fn n(x: u8) -> NotaMidi {
        NotaMidi::nova(x).expect("nota válida")
    }

    fn quadro(ctx: &Context, e: &mut EstadoEspelho, eventos: Vec<Event>) {
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            events: eventos,
            ..Default::default()
        };
        ctx.run_ui(entrada, |ui| desenhar_tela(ui, e))
            .drop_without_applying_deltas();
    }

    #[test]
    fn f1_abre_e_fecha_a_ajuda_e_ctrl_f1_nao() {
        let ctx = Context::default();
        let mut e = EstadoEspelho::novo();
        quadro(&ctx, &mut e, vec![tecla_pc(Key::F1, true)]);
        assert!(e.ajuda_aberta);
        quadro(&ctx, &mut e, vec![tecla_pc(Key::F1, false)]);
        quadro(&ctx, &mut e, vec![tecla_pc(Key::Escape, true)]);
        assert!(!e.ajuda_aberta);
        let ctrl_f1 = Event::Key {
            key: Key::F1,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        };
        quadro(&ctx, &mut e, vec![ctrl_f1]);
        assert!(!e.ajuda_aberta, "Ctrl+F1 é do Ribbon");
    }

    fn quadro_embutido(ctx: &Context, e: &mut EstadoEspelho, eventos: Vec<Event>) {
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            events: eventos,
            ..Default::default()
        };
        ctx.run_ui(entrada, |ui| {
            // Como a tela Acordes: botões antes e o teclado embutido (duas vezes, para provar
            // que a nota não é lida em dobro).
            let _ = ui.button("Dicionário de acordes");
            desenhar_teclado_embutido(ui, e);
            desenhar_teclado_embutido(ui, e);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn teclado_embutido_toca_pelo_teclado_do_notebook() {
        let ctx = Context::default();
        let mut e = EstadoEspelho::novo();
        // Acorde de Dó maior: A (Dó) D (Mi) G (Sol) juntos.
        quadro_embutido(
            &ctx,
            &mut e,
            vec![
                tecla_pc(Key::A, true),
                tecla_pc(Key::D, true),
                tecla_pc(Key::G, true),
            ],
        );
        assert!(e.teclas().esta_ligada(n(60)));
        assert!(e.teclas().esta_ligada(n(64)));
        assert!(e.teclas().esta_ligada(n(67)));
        assert_eq!(e.drenar_simulados().len(), 3, "cada nota uma vez só");
        quadro_embutido(&ctx, &mut e, vec![tecla_pc(Key::F1, true)]);
        assert!(
            e.ajuda_aberta,
            "F1 também abre a ajuda fora da tela Teclado"
        );
        quadro_embutido(
            &ctx,
            &mut e,
            vec![
                tecla_pc(Key::A, false),
                tecla_pc(Key::D, false),
                tecla_pc(Key::G, false),
            ],
        );
        assert_eq!(e.teclas().quantidade(), 0);
    }

    #[test]
    fn numero_muda_a_oitava_e_a_tecla_toca_nela() {
        let ctx = Context::default();
        let mut e = EstadoEspelho::novo();
        quadro(&ctx, &mut e, vec![tecla_pc(Key::Num1, true)]);
        quadro(&ctx, &mut e, vec![tecla_pc(Key::Num1, false)]);
        quadro(&ctx, &mut e, vec![tecla_pc(Key::A, true)]);
        assert!(e.teclas().esta_ligada(n(36)));
    }

    fn tecla_pc(key: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// Centro (px) da tecla `indice`, pelo último desenho.
    fn centro(e: &EstadoEspelho, indice: usize) -> Pos2 {
        let d = e.ultimo_desenho.as_ref().expect("já desenhou");
        let geo = geometria(e.teclado());
        let r = retangulo_da_tecla(d.area_teclas, d.largura_branca, &geo[indice]);
        match geo[indice].cor {
            CorTecla::Branca => Pos2::new(r.center().x, r.bottom() - 0.4 * d.largura_branca),
            CorTecla::Preta => r.center(),
        }
    }

    fn mouse(pos: Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    fn preparar() -> (Context, EstadoEspelho) {
        let ctx = Context::default();
        let mut e = EstadoEspelho::novo();
        for _ in 0..3 {
            quadro(&ctx, &mut e, Vec::new());
        }
        (ctx, e)
    }

    fn roda(dy: f32) -> Event {
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        }
    }

    /// Roda sobre o teclado vários quadros; devolve o bend acumulado.
    fn rolar_sobre(ctx: &Context, e: &mut EstadoEspelho, pos: Pos2, dy: f32) -> i16 {
        quadro(ctx, e, vec![Event::PointerMoved(pos), roda(dy)]);
        for _ in 0..30 {
            quadro(ctx, e, Vec::new());
        }
        e.roda_bend.valor_atual()
    }

    #[test]
    fn roda_do_mouse_sobre_o_teclado_curva_para_cima_e_para_baixo_sem_tocar_nota() {
        let (ctx, mut e) = preparar();
        let pos = centro(&e, 20);
        let cima = rolar_sobre(&ctx, &mut e, pos, 1.0);
        assert!(cima > 1000, "roda para cima sobe a afinação: {cima}");
        assert_eq!(e.teclas().quantidade(), 0, "rolar não toca tecla");
        e.roda_bend.zerar();
        let baixo = rolar_sobre(&ctx, &mut e, pos, -1.0);
        assert!(baixo < -1000, "roda para baixo desce: {baixo}");
    }

    #[test]
    fn roda_fora_do_teclado_nao_curva() {
        let (ctx, mut e) = preparar();
        // Canto da janela, fora do teclado.
        let v = rolar_sobre(&ctx, &mut e, Pos2::new(2.0, 790.0), 1.0);
        assert_eq!(v, 0);
    }

    #[test]
    fn desenha_as_61_teclas_sem_panico_em_varios_zooms() {
        let (ctx, mut e) = preparar();
        for z in [ZOOM_MIN, 0.8, 1.0, 1.7, ZOOM_MAX] {
            e.definir_zoom(z);
            quadro(&ctx, &mut e, Vec::new());
            quadro(&ctx, &mut e, Vec::new());
            let d = e.ultimo_desenho.as_ref().expect("desenhou");
            assert_eq!(d.desenhadas, 61);
            assert!((d.largura_branca - LARGURA_BRANCA_BASE_PX * z).abs() < 1e-4);
        }
    }

    #[test]
    fn clicar_numa_tecla_liga_a_nota_certa_e_soltar_apaga_so_ela() {
        let (ctx, mut e) = preparar();
        let i = e.teclado().indice_de(n(60)).expect("Dó central na faixa");
        let pos = centro(&e, i);
        quadro(&ctx, &mut e, vec![Event::PointerMoved(pos)]);
        quadro(&ctx, &mut e, mouse(pos, true));
        quadro(&ctx, &mut e, Vec::new());
        assert!(e.teclas().esta_ligada(n(60)), "{:?}", e.erro());
        assert_eq!(e.teclas().quantidade(), 1);
        assert_eq!(e.ultimo_desenho.as_ref().expect("d").destacadas, vec![i]);
        assert_eq!(e.nota_atual().expect("nota").midi, 60);

        quadro(&ctx, &mut e, mouse(pos, false));
        quadro(&ctx, &mut e, Vec::new());
        assert_eq!(e.teclas().quantidade(), 0);
        assert!(e.ultimo_desenho.as_ref().expect("d").destacadas.is_empty());
    }

    #[test]
    fn clicar_numa_tecla_preta_liga_a_preta_e_nao_a_branca_vizinha() {
        let (ctx, mut e) = preparar();
        let i = e.teclado().indice_de(n(61)).expect("Dó♯4 na faixa");
        let pos = centro(&e, i);
        quadro(&ctx, &mut e, vec![Event::PointerMoved(pos)]);
        quadro(&ctx, &mut e, mouse(pos, true));
        quadro(&ctx, &mut e, Vec::new());
        assert!(e.teclas().esta_ligada(n(61)));
        assert!(!e.teclas().esta_ligada(n(60)) && !e.teclas().esta_ligada(n(62)));
        quadro(&ctx, &mut e, mouse(pos, false));
    }

    #[test]
    fn cada_uma_das_61_teclas_responde_ao_clique_na_nota_correta() {
        let (ctx, mut e) = preparar();
        for i in 0..61 {
            let pos = centro(&e, i);
            quadro(&ctx, &mut e, vec![Event::PointerMoved(pos)]);
            quadro(&ctx, &mut e, mouse(pos, true));
            quadro(&ctx, &mut e, Vec::new());
            let esperada = e.teclado().nota_de(i).expect("índice válido");
            let ligadas: Vec<u8> = e.teclas().notas_ligadas().map(|n| n.numero()).collect();
            assert_eq!(ligadas, vec![esperada.numero()], "tecla {i}");
            quadro(&ctx, &mut e, mouse(pos, false));
            quadro(&ctx, &mut e, Vec::new());
            assert_eq!(e.teclas().quantidade(), 0, "tecla {i} ficou presa");
        }
    }

    #[test]
    fn tecla_do_pc_liga_e_solta() {
        let (ctx, mut e) = preparar();
        quadro(&ctx, &mut e, vec![tecla_pc(Key::A, true)]);
        assert!(e.teclas().esta_ligada(n(60)));
        assert_eq!(e.ultimo_desenho.as_ref().expect("d").destacadas.len(), 1);
        quadro(&ctx, &mut e, vec![tecla_pc(Key::W, true)]);
        assert!(e.teclas().esta_ligada(n(61)) && e.teclas().esta_ligada(n(60)));
        quadro(&ctx, &mut e, vec![tecla_pc(Key::A, false)]);
        assert!(!e.teclas().esta_ligada(n(60)));
        assert!(e.teclas().esta_ligada(n(61)), "só a nota solta apaga");
        quadro(&ctx, &mut e, vec![tecla_pc(Key::W, false)]);
        assert_eq!(e.teclas().quantidade(), 0);
    }

    #[test]
    fn atalho_com_ctrl_nao_toca_nota() {
        let (ctx, mut e) = preparar();
        let ev = Event::Key {
            key: Key::T,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        quadro(&ctx, &mut e, vec![ev]);
        assert_eq!(
            e.teclas().quantidade(),
            0,
            "Ctrl+T é da casca, não uma nota"
        );
    }

    #[test]
    fn dez_notas_simultaneas_ficam_destacadas_e_soltar_uma_preserva_as_outras() {
        let (ctx, mut e) = preparar();
        let dez = [
            Key::A,
            Key::S,
            Key::D,
            Key::F,
            Key::G,
            Key::H,
            Key::J,
            Key::K,
            Key::L,
            Key::Semicolon,
        ];
        quadro(
            &ctx,
            &mut e,
            dez.iter().map(|k| tecla_pc(*k, true)).collect(),
        );
        quadro(&ctx, &mut e, Vec::new());
        assert_eq!(e.teclas().quantidade(), 10);
        let d = e.ultimo_desenho.as_ref().expect("d");
        assert_eq!(d.destacadas.len(), 10);
        assert_eq!(e.rotulos_ativos().len(), 10);

        quadro(&ctx, &mut e, vec![tecla_pc(Key::F, false)]);
        quadro(&ctx, &mut e, Vec::new());
        let d = e.ultimo_desenho.as_ref().expect("d");
        assert_eq!(d.destacadas.len(), 9);
        assert!(!e.teclas().esta_ligada(n(65)));
        for k in dez.iter().filter(|k| **k != Key::F) {
            let nota = e.nota_da_tecla_pc(*k).expect("mapeada");
            assert!(e.teclas().esta_ligada(nota), "{k:?} perdeu o estado");
        }
    }

    #[test]
    fn aviso_de_simulacao_aparece_enquanto_a_fonte_for_simulacao() {
        let (ctx, mut e) = preparar();
        assert_eq!(e.aviso_simulacao(), Some(AVISO_SIMULACAO));
        assert!(
            e.ultimo_desenho
                .as_ref()
                .expect("d")
                .aviso_simulacao_visivel
        );
        quadro(&ctx, &mut e, vec![tecla_pc(Key::A, true)]);
        assert!(
            e.ultimo_desenho
                .as_ref()
                .expect("d")
                .aviso_simulacao_visivel,
            "o aviso é permanente, com ou sem nota tocando"
        );
    }

    #[test]
    fn aviso_some_com_fonte_fisica_e_volta_com_simulacao() {
        use piano_tutor_core::teclado::{AcaoTecla, EventoTecla, OrigemEventos};
        let (ctx, mut e) = preparar();
        e.aplicar_evento(EventoTecla {
            origem: OrigemEventos::DispositivoFisico,
            acao: AcaoTecla::Ligar,
            nota: n(60),
        })
        .expect("na faixa");
        quadro(&ctx, &mut e, Vec::new());
        assert!(
            !e.ultimo_desenho
                .as_ref()
                .expect("d")
                .aviso_simulacao_visivel
        );
        quadro(&ctx, &mut e, vec![tecla_pc(Key::D, true)]);
        assert!(
            e.ultimo_desenho
                .as_ref()
                .expect("d")
                .aviso_simulacao_visivel
        );
    }

    #[test]
    fn perder_o_foco_da_janela_solta_a_simulacao() {
        let (ctx, mut e) = preparar();
        quadro(&ctx, &mut e, vec![tecla_pc(Key::A, true)]);
        assert_eq!(e.teclas().quantidade(), 1);
        // A integração (eframe) marca `focused = false` no RawInput ao perder o foco.
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            focused: false,
            events: vec![Event::WindowFocused(false)],
            ..Default::default()
        };
        ctx.run_ui(entrada, |ui| desenhar_tela(ui, &mut e))
            .drop_without_applying_deltas();
        assert_eq!(
            e.teclas().quantidade(),
            0,
            "nota presa depois de perder foco"
        );
    }

    #[test]
    fn texto_da_tela_nao_usa_glifos_que_a_fonte_embutida_nao_tem() {
        assert_eq!(texto_tela("Dó♯4"), "Dó#4");
        assert_eq!(texto_tela("Ré♭3"), "Réb3");
        assert_eq!(texto_tela("Sol"), "Sol");
        // O núcleo segue com ♯/♭: só a exibição troca.
        assert_eq!(
            rotulo(n(61), piano_tutor_core::teclado::ConfigNomes::default()),
            "Dó♯4"
        );
        assert_eq!(
            rotulo_tela(n(61), piano_tutor_core::teclado::ConfigNomes::default()),
            "Dó#4"
        );
    }

    #[test]
    fn tecla_ligada_nao_depende_so_da_cor() {
        // Contorno 3 px e marca de forma só existem na tecla ligada; a cor muda também.
        let (ctx, mut e) = preparar();
        let formas = |ctx: &Context, e: &mut EstadoEspelho| {
            let entrada = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
                ..Default::default()
            };
            let saida = ctx.run_ui(entrada, |ui| desenhar_tela(ui, e));
            let total = saida.shapes.len();
            saida.drop_without_applying_deltas();
            total
        };
        let sem = formas(&ctx, &mut e);
        e.pressionar_simulado(n(60));
        let com = formas(&ctx, &mut e);
        assert!(
            com > sem,
            "tecla ligada deve acrescentar formas ({sem} -> {com})"
        );
    }

    #[test]
    fn desenha_em_3_temas_sem_panico() {
        use crate::app::{AppPianoTutor, config};
        use crate::estado::temas;
        use bancada_casca::Casca;

        let mut c = Casca::nova(AppPianoTutor::novo(), config()).expect("tokens e temas");
        let ctx = Context::default();
        let entrada = |eventos: Vec<Event>| RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            events: eventos,
            ..Default::default()
        };
        // Abre a tela Espelho pela rota e desenha em cada tema, com notas ligadas.
        c.abrir(&ctx, "teclado".into(), bancada_casca::Local::Centro);
        for tema in temas() {
            c.definir_aparencia(Some(tema.id), None, None);
            c.app.espelho.pressionar_simulado(n(60));
            c.app.espelho.pressionar_simulado(n(64));
            c.app.espelho.pressionar_simulado(n(67));
            for _ in 0..2 {
                ctx.run_ui(entrada(Vec::new()), |ui| c.desenhar(ui))
                    .drop_without_applying_deltas();
            }
            assert_eq!(
                c.app.espelho.ultimo_desenho.as_ref().expect("d").desenhadas,
                61
            );
            assert_eq!(
                c.app
                    .espelho
                    .ultimo_desenho
                    .as_ref()
                    .expect("d")
                    .destacadas
                    .len(),
                3
            );
            c.app.espelho.limpar_tudo();
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
    }
}
