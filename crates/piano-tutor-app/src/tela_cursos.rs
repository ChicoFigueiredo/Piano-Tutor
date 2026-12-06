//! Páginas dos Cursos (M4, etapa 5, parte do aluno): a Ficha do Curso, a Seção e o componente da
//! Aula (vídeo, Player de Aula, ou partitura e teclado, conforme o conteúdo), com Praticar, áudio
//! do professor com cursor, Chamada e resposta e a legenda do professor.
//!
//! Quem leva a cada página é o menu lateral (a Árvore do Curso, em [`crate::arvore_curso`]):
//! aqui não há mais lista de Seções e Aulas, nem escolha de Curso (o seletor é desenhado pelo
//! app) nem "voltar às Lições". A tela só mexe no [`EstadoCursos`]; o que atravessa várias partes
//! do app (professor, Chamada e resposta, navegação) volta como [`AcaoCursos`] para o app
//! executar. Texto e símbolo sempre juntos: nunca só cor.

pub use crate::arvore_curso::SELO_NAO_REVISADO;
use crate::arvore_curso::{
    DestinoCurso, TelaDaAula, achar_licao, escolher_tela, tela_efetiva, tem_video_do_tutor,
};
use crate::chamada_app::{ChamadaAtiva, FeedbackVisual};
use crate::cursos::{EstadoCursos, Mensagem, Selo, formatar_instante};
use crate::espelho::EstadoEspelho;
use crate::exercicios::EstadoExercicios;
use crate::professor::Professor;
use crate::som::ServicoSom;
use crate::tela_espelho::desenhar_teclado_embutido;
use crate::tela_partitura::{OpcoesTela, desenhar_corpo};
use bancada_casca::egui::{Button, Color32, RichText, ScrollArea, TextEdit, Ui};
use piano_tutor_curso::Modo;

/// O que a tela pede ao app (além do que ela mesma faz no [`EstadoCursos`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcaoCursos {
    /// Um Exercício de Curso acabou de abrir: o professor diz o `antes`.
    AbriuExercicio,
    OuvirProfessor,
    IniciarChamadaCurso,
    IniciarChamadaFabrica,
    PararChamada,
    ProfessorFala(bool),
    /// Preferência "Usar conteúdo não revisado" mudou (o app grava e fecha o que ficou sem uso).
    UsarNaoRevisado(bool),
    /// O Roteiro de Aula pediu que o professor diga este texto.
    Dizer(String),
    /// Abrir o exercício de fábrica de índice `i` na tela Exercícios.
    IrParaFabrica(usize),
}

/// O que a tela precisa saber do resto do app.
pub struct ContextoCursos<'a> {
    pub professor: &'a Professor,
    pub chamada: Option<&'a ChamadaAtiva>,
    pub fabrica: &'a EstadoExercicios,
}

fn mensagem(ui: &mut Ui, m: &Mensagem) {
    if m.erro {
        ui.label(RichText::new(format!("[X] {}", m.texto)).color(crate::cores::perigo(ui.ctx())));
    } else {
        ui.label(RichText::new(&m.texto).weak());
    }
}

fn cor_do_selo(ctx: &bancada_casca::egui::Context, s: Selo) -> Option<Color32> {
    match s {
        Selo::Fabrica | Selo::Confiavel => Some(crate::cores::sucesso(ctx)),
        Selo::ChaveDesconhecida => Some(crate::cores::aviso(ctx)),
        Selo::AssinaturaInvalida => Some(crate::cores::perigo(ctx)),
    }
}

/// Desenha a página do destino e devolve o que o app deve executar. O Curso do destino já é o
/// escolhido (o app o seleciona ao abrir a rota); o destino de fábrica não passa por aqui.
pub fn desenhar_tela(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    som: &mut ServicoSom,
    espelho: &mut EstadoEspelho,
    ctx: &ContextoCursos<'_>,
    destino: &DestinoCurso,
) -> Vec<AcaoCursos> {
    let mut acoes = Vec::new();
    pedir_edicao_do_ambiente(e);
    ScrollArea::vertical()
        .id_salt("cursos-vertical")
        .auto_shrink([false, false])
        .show(ui, |ui| match destino {
            DestinoCurso::Ficha => desenhar_ficha(ui, e, ctx, &mut acoes),
            DestinoCurso::Secao { secao, .. } => desenhar_secao(ui, e, secao),
            DestinoCurso::Aula { licao, .. } => {
                desenhar_aula(ui, e, som, espelho, ctx, licao, None, &mut acoes);
            }
            DestinoCurso::Exercicio {
                licao, exercicio, ..
            } => desenhar_aula(ui, e, som, espelho, ctx, licao, Some(exercicio), &mut acoes),
        });
    acoes
}

/// Para testar: `PIANO_TUTOR_PLAYER=<curso>/<lição>/<exercício>/editar` abre o editor de
/// sincronia assim que o Player de Aula abre (o Player em si abre pela rota, que o app monta
/// a partir da mesma variável: ver `AppPianoTutor::rota_inicial`).
fn pedir_edicao_do_ambiente(e: &mut EstadoCursos) {
    static FEITO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if e.player.is_none() || FEITO.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Ok(pedido) = std::env::var("PIANO_TUTOR_PLAYER") else {
        return;
    };
    if pedido.split('/').nth(3) == Some("editar")
        && let Some(p) = &mut e.player
    {
        p.pedir_edicao = Some(true);
    }
}

// --- Ficha do Curso ---------------------------------------------------------------------------

/// A Ficha do Curso escolhido: autor, licenciado, licença, chave e selo, progresso, "Usar
/// conteúdo não revisado", a pasta dos vídeos e a instalação de pacote.
fn desenhar_ficha(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    ctx: &ContextoCursos<'_>,
    acoes: &mut Vec<AcaoCursos>,
) {
    ui.heading("Ficha do Curso");
    ui.add_space(4.0);
    let idx = e.indice_selecionado();
    // Sem clonar o Curso: com ~150 Lições a cópia por quadro pesaria.
    let curso = &e.cursos[idx];
    ui.group(|ui| {
        ui.label(RichText::new(&curso.titulo).size(20.0).strong());
        ui.label(format!("Autor: {}", curso.autor));
        if let Some(l) = &curso.licenciado {
            ui.label(format!("Licenciado para: {l}"));
        }
        if let Some(l) = &curso.licenca {
            ui.label(RichText::new(l).weak());
        }
        if let Some(k) = &curso.chave_curta {
            ui.label(format!("Chave de quem assinou: {k}"));
        }
        let mut selo = RichText::new(format!(
            "Selo: {} {}",
            curso.selo.simbolo(),
            curso.selo.rotulo()
        ))
        .strong();
        if let Some(c) = cor_do_selo(ui.ctx(), curso.selo) {
            selo = selo.color(c);
        }
        ui.label(selo);
        ui.label(RichText::new(curso.selo.explicacao()).weak());
    });
    ui.add_space(4.0);
    if curso.e_fabrica() {
        desenhar_progresso_da_fabrica(ui, ctx.fabrica);
    } else {
        desenhar_progresso_e_preferencias(ui, e, idx, acoes);
    }
    ui.add_space(6.0);
    desenhar_instalacao(ui, e);
}

fn desenhar_progresso_da_fabrica(ui: &mut Ui, fabrica: &EstadoExercicios) {
    let feitos = (0..fabrica.exercicios.len())
        .filter(|i| fabrica.concluido(*i))
        .count();
    ui.label(
        RichText::new(format!(
            "Seu progresso: {feitos} de {} exercício(s) concluído(s)",
            fabrica.exercicios.len()
        ))
        .strong(),
    );
    ui.label(
        RichText::new("As Lições e os Exercícios estão no menu à esquerda, em Cursos.").weak(),
    );
}

fn desenhar_progresso_e_preferencias(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    idx: usize,
    acoes: &mut Vec<AcaoCursos>,
) {
    let permitir = e.usar_nao_revisado;
    let (feitos, total) = e.resumo_de_progresso(&e.cursos[idx]);
    let aguardando = e.cursos[idx].aguardando;
    ui.label(
        RichText::new(format!(
            "Seu progresso: {feitos} de {total} exercício(s) concluído(s)"
        ))
        .strong(),
    );
    let mut usar = permitir;
    if ui
        .checkbox(&mut usar, "Usar conteúdo não revisado")
        .on_hover_text(
            "Ligado: exercícios e falas do professor que o tutor ainda não revisou (hipótese ou \
             em revisão) abrem e tocam normalmente, marcados «não revisado». Desligado: só o \
             conteúdo aprovado. Conteúdo rejeitado nunca é usado. Fica salvo.",
        )
        .changed()
    {
        acoes.push(AcaoCursos::UsarNaoRevisado(usar));
    }
    if !permitir && aguardando > 0 {
        ui.label(
            RichText::new(format!(
                "[!] {} aguardando revisão do tutor (ainda não aparecem para praticar).",
                exercicios_aguardando(aguardando)
            ))
            .color(crate::cores::aviso(ui.ctx())),
        );
    }
    desenhar_pasta_de_videos(ui, e);
    // O aviso do vídeo fica junto do campo da pasta: sem ele o botão "Usar esta pasta" parecia
    // não fazer nada.
    if let Some(m) = &e.aviso_video {
        mensagem(ui, m);
    }
}

fn desenhar_instalacao(ui: &mut Ui, e: &mut EstadoCursos) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Instalar pacote de Curso (.ptcurso):");
        ui.add(
            TextEdit::singleline(&mut e.campo_pacote)
                .hint_text("/caminho/curso.ptcurso")
                .desired_width(320.0),
        );
        let instalando = e.instalando();
        if ui
            .add_enabled(!instalando, Button::new("Instalar pacote…"))
            .on_hover_text(
                "Confere a assinatura e os arquivos do pacote e o instala na pasta de dados. \
                 Nada do pacote é executado.",
            )
            .clicked()
        {
            let c = e.campo_pacote.clone();
            e.iniciar_instalacao(&c);
        }
        if instalando {
            ui.spinner();
        }
    });
    if let Some(m) = &e.mensagem {
        mensagem(ui, m);
    }
}

/// "1 exercício" / "3 exercícios".
pub fn exercicios_aguardando(n: usize) -> String {
    if n == 1 {
        "1 exercício".to_owned()
    } else {
        format!("{n} exercícios")
    }
}

/// "1 não revisado" / "3 não revisados".
pub fn nao_revisados(n: usize) -> String {
    if n == 1 {
        "1 não revisado".to_owned()
    } else {
        format!("{n} não revisados")
    }
}

fn selo_nao_revisado(ui: &mut Ui) {
    ui.label(
        RichText::new(SELO_NAO_REVISADO)
            .small()
            .color(crate::cores::aviso(ui.ctx())),
    )
    .on_hover_text(
        "O tutor ainda não revisou este conteúdo (hipótese ou em revisão). Pode conter \
             erros; use por sua conta.",
    );
}

// --- Seção ------------------------------------------------------------------------------------

/// A página da Seção: título e o que falta; as Aulas estão no menu.
fn desenhar_secao(ui: &mut Ui, e: &EstadoCursos, secao: &str) {
    let curso = e.curso_selecionado();
    let Some(s) = curso.arvore.iter().find(|s| s.id == secao) else {
        ui.label("Esta Seção não existe mais neste Curso.");
        return;
    };
    ui.heading(format!("Seção {}: {}", s.numero, s.titulo));
    ui.label(RichText::new(&curso.titulo).weak());
    let progresso = e.progresso(&curso.id);
    let permitir = e.usar_nao_revisado;
    let (mut total, mut feitos) = (0, 0);
    for l in &s.licoes {
        for x in l.visiveis(permitir) {
            total += 1;
            feitos += usize::from(progresso.concluido(&x.id));
        }
    }
    ui.label(format!(
        "{} Aula(s). Seu progresso: {feitos} de {total} exercício(s) concluído(s).",
        s.licoes.len()
    ));
    ui.label(RichText::new("Escolha uma Aula no menu à esquerda, em Cursos.").weak());
}

// --- Aula -------------------------------------------------------------------------------------

/// A tela que o conteúdo da Aula pede, sem olhar se o vídeo abriu (isso é [`tela_efetiva`]).
pub fn tela_da_aula(e: &EstadoCursos, licao: &str) -> Option<(TelaDaAula, usize)> {
    let l = achar_licao(e.curso_selecionado(), licao)?;
    let n = l.visiveis(e.usar_nao_revisado).count();
    Some((escolher_tela(false, tem_video_do_tutor(l), n), n))
}

/// O componente da Aula, com a tela escolhida automaticamente pelo conteúdo: só vídeo, o Player
/// de Aula (vídeo, partitura e teclado) ou partitura e teclado.
#[allow(clippy::too_many_arguments)]
fn desenhar_aula(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    som: &mut ServicoSom,
    espelho: &mut EstadoEspelho,
    ctx: &ContextoCursos<'_>,
    licao: &str,
    exercicio: Option<&str>,
    acoes: &mut Vec<AcaoCursos>,
) {
    let Some((tela, n)) = tela_da_aula(e, licao) else {
        ui.label("Esta Aula não existe mais neste Curso.");
        return;
    };
    let efetiva = tela_efetiva(tela, n, e.player.is_some());
    match efetiva {
        TelaDaAula::Player | TelaDaAula::Video => {
            desenhar_cabecalho_da_aula(ui, e, ctx, licao, acoes);
            if efetiva == TelaDaAula::Player {
                crate::tela_player_aula::desenhar_player(ui, e, espelho);
            } else {
                crate::tela_player_aula::desenhar_so_video(ui, e);
            }
            if let Some(p) = &mut e.player {
                acoes.extend(p.falas.drain(..).map(AcaoCursos::Dizer));
            }
        }
        TelaDaAula::PartituraETeclado => {
            // A Aula tem vídeo, mas ele não abriu: o aviso e a pasta ficam à vista.
            if tela != TelaDaAula::PartituraETeclado {
                desenhar_video_que_nao_abriu(ui, e, licao, exercicio);
            }
            if e.aberto.as_ref().is_some_and(|a| a.licao_id == licao) {
                desenhar_exercicio(ui, e, som, espelho, ctx, acoes);
            } else {
                ui.label(
                    "Este Exercício não está disponível (veja \"Usar conteúdo não revisado\").",
                );
            }
        }
        TelaDaAula::Vazia => {
            if tela != TelaDaAula::Vazia {
                desenhar_video_que_nao_abriu(ui, e, licao, exercicio);
            } else {
                ui.label("Esta Aula não tem vídeo nem Exercícios para mostrar.");
            }
        }
        TelaDaAula::Fabrica => {}
    }
}

/// Topo da Aula com vídeo: de onde veio e os avisos.
fn desenhar_cabecalho_da_aula(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    ctx: &ContextoCursos<'_>,
    licao: &str,
    _acoes: &mut Vec<AcaoCursos>,
) {
    let curso = e.curso_selecionado();
    let titulo = achar_licao(curso, licao)
        .map_or_else(String::new, |l| format!("Aula {}: {}", l.numero, l.titulo));
    ui.heading(format!("{} · {titulo}", curso.titulo));
    if let Some(m) = &e.aviso_video {
        mensagem(ui, m);
    }
    if let Some(m) = &e.mensagem {
        mensagem(ui, m);
    }
    desenhar_legenda_do_professor(ui, ctx.professor);
}

/// O vídeo da Aula não abriu (arquivo não achado, pasta não indicada): o aviso, o campo da
/// pasta e um botão para tentar de novo.
fn desenhar_video_que_nao_abriu(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    licao: &str,
    exercicio: Option<&str>,
) {
    if let Some(m) = &e.aviso_video {
        mensagem(ui, m);
    }
    desenhar_pasta_de_videos(ui, e);
    if ui
        .button("Tentar abrir o vídeo")
        .on_hover_text("Abre o vídeo desta Aula depois de indicar a pasta dos vídeos")
        .clicked()
    {
        crate::tela_player_aula::abrir_player(e, licao, exercicio);
    }
    ui.add_space(6.0);
}

fn desenhar_pasta_de_videos(ui: &mut Ui, e: &mut EstadoCursos) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Pasta dos vídeos do Curso:");
        ui.add(
            TextEdit::singleline(&mut e.campo_videos)
                .hint_text("/pasta/com/os/vídeos")
                .desired_width(320.0),
        );
        if ui
            .button("Usar esta pasta")
            .on_hover_text(
                "Os vídeos ficam no seu computador; o Curso só diz o nome do arquivo e o instante",
            )
            .clicked()
        {
            let c = e.campo_videos.clone();
            e.definir_pasta_de_videos(&c);
        }
    });
}

// --- Exercício aberto -------------------------------------------------------------------------

/// A legenda do que o professor disse (e os avisos de voz e de Roteiro). O interruptor
/// "Professor fala" não está aqui: é por Aula e vem de `AppPianoTutor::desenhar_controles_da_aula`.
pub fn desenhar_legenda_do_professor(ui: &mut Ui, professor: &Professor) {
    if professor.ligado() {
        if let Some(t) = professor.legenda() {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("Professor: «{t}»")).size(16.0));
                    if professor.legenda_nao_revisada() {
                        selo_nao_revisado(ui);
                    }
                });
            });
        }
        if let Some(a) = professor.aviso_de_voz() {
            ui.label(RichText::new(format!("[!] {a}")).weak());
        }
        if !professor.tem_falas_para_dizer() {
            let aviso = if professor.usar_nao_revisado() {
                "Este exercício não tem falas no Roteiro: o professor fica em silêncio."
            } else {
                "Este exercício ainda não tem falas aprovadas: o professor fica em silêncio."
            };
            ui.label(RichText::new(aviso).weak());
        }
    }
}

/// Painel da Chamada e resposta em andamento: estado, anúncio, resultado e como parar.
pub fn desenhar_painel_chamada(ui: &mut Ui, c: &ChamadaAtiva) -> Vec<AcaoCursos> {
    let mut acoes = Vec::new();
    ui.group(|ui| {
        let (n, total) = c.progresso();
        ui.label(RichText::new(format!("Chamada e resposta · chamada {n} de {total}")).strong());
        let cor = match &c.feedback {
            Some(FeedbackVisual { acertou: true, .. }) => Some(crate::cores::sucesso(ui.ctx())),
            Some(_) => Some(crate::cores::perigo(ui.ctx())),
            None => None,
        };
        let mut estado = RichText::new(c.texto_do_estado()).size(26.0).strong();
        if let Some(cor) = cor {
            estado = estado.color(cor);
        }
        ui.label(estado);
        if let Some(f) = &c.feedback
            && !f.detalhe.is_empty()
        {
            ui.label(&f.detalhe);
        }
        if let Some(a) = &c.anuncio {
            ui.label(RichText::new(format!("Professor: «{a}»")).weak());
        }
        let rotulo = if c.concluida() {
            "Fechar a chamada"
        } else {
            "Parar a chamada"
        };
        if ui.button(rotulo).clicked() {
            acoes.push(AcaoCursos::PararChamada);
        }
    });
    acoes
}

fn desenhar_exercicio(
    ui: &mut Ui,
    e: &mut EstadoCursos,
    som: &mut ServicoSom,
    espelho: &mut EstadoEspelho,
    ctx: &ContextoCursos<'_>,
    acoes: &mut Vec<AcaoCursos>,
) {
    let Some(a) = e.aberto.clone() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("Exercício: {}", a.exercicio.titulo))
                .size(22.0)
                .strong(),
        );
        if a.exercicio.nao_revisado() {
            selo_nao_revisado(ui);
        }
    });
    ui.label(
        RichText::new(format!(
            "{} · Aula {}: {}",
            a.curso_titulo, a.licao_numero, a.licao_titulo
        ))
        .weak(),
    );
    let chamada_ativa = ctx.chamada.is_some_and(|c| !c.concluida());
    let modo_chamada = a.modo() == Modo::ChamadaEResposta;
    ui.horizontal_wrapped(|ui| {
        let botao_chamada = |ui: &mut Ui, acoes: &mut Vec<AcaoCursos>| {
            let r = ui
                .add_enabled(!chamada_ativa, Button::new("Chamada e resposta"))
                .on_hover_text(
                    "O professor anuncia e toca uma frase de 2 compassos; você a repete no teclado",
                );
            if r.clicked() {
                acoes.push(AcaoCursos::IniciarChamadaCurso);
            }
        };
        if modo_chamada {
            botao_chamada(ui, acoes);
        }
        let tem_audio = a.audio.is_some();
        let tocando = e.midia.audio_tocando();
        if tocando {
            if ui.button("Parar o professor").clicked() {
                e.parar_professor();
            }
        } else if ui
            .add_enabled(tem_audio, Button::new("Ouvir o professor"))
            .on_hover_text(if tem_audio {
                "Toca o áudio do tutor (mpv); o cursor da partitura acompanha"
            } else {
                "Este exercício não traz áudio do professor"
            })
            .clicked()
        {
            acoes.push(AcaoCursos::OuvirProfessor);
        }
        if ui
            .add_enabled(a.aula.is_some(), Button::new("Ver vídeo"))
            .on_hover_text(
                "Abre o Player de Aula: vídeo, partitura e teclado juntos, no instante em que o \
                 tutor toca este exercício",
            )
            .clicked()
        {
            let (l, x) = (a.licao_id.clone(), a.exercicio.id.clone());
            crate::tela_player_aula::abrir_player(e, &l, Some(&x));
        }
        if !modo_chamada {
            botao_chamada(ui, acoes);
        }
    });
    if modo_chamada {
        ui.label(
            RichText::new("Este exercício é de chamada e resposta: ouça o professor e repita.")
                .weak(),
        );
    }
    if e.midia.audio_tocando() {
        ui.label(RichText::new("Ouvindo o professor… o cursor segue o áudio.").weak());
    }
    if let Some(t) = a.exercicio.trecho_aula {
        ui.label(
            RichText::new(format!(
                "No vídeo da Aula: de {} a {}.",
                formatar_instante(t.inicio_s),
                formatar_instante(t.fim_s)
            ))
            .weak(),
        );
    }
    if let Some(m) = &e.aviso_video {
        mensagem(ui, m);
    }
    if let Some(m) = &e.mensagem {
        mensagem(ui, m);
    }
    desenhar_legenda_do_professor(ui, ctx.professor);
    if let Some(c) = ctx.chamada {
        acoes.extend(desenhar_painel_chamada(ui, c));
    }
    ui.add_space(4.0);
    let cursor = e.cursor_do_audio();
    desenhar_corpo(
        ui,
        &mut e.partitura,
        som,
        OpcoesTela {
            com_titulo: false,
            com_origem: false,
            com_exportacao: false,
            com_selecao: false,
            cursor_externo: cursor,
        },
    );
    ui.add_space(4.0);
    desenhar_teclado_embutido(ui, espelho);
}

// Para a tela Exercícios (fábrica): o botão da Chamada e resposta e o painel.

/// Botão "Chamada e resposta" (só em acordes e intervalos) e o painel da chamada em curso.
pub fn desenhar_chamada_de_fabrica(
    ui: &mut Ui,
    habilitado: bool,
    chamada: Option<&ChamadaAtiva>,
) -> Vec<AcaoCursos> {
    let mut acoes = Vec::new();
    let ativa = chamada.is_some_and(|c| !c.concluida());
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(habilitado && !ativa, Button::new("Chamada e resposta"))
            .on_hover_text(if habilitado {
                "O professor anuncia e toca cada acorde ou intervalo; você o repete no teclado"
            } else {
                "Só nos exercícios de acordes e intervalos"
            })
            .clicked()
        {
            acoes.push(AcaoCursos::IniciarChamadaFabrica);
        }
    });
    if let Some(c) = chamada {
        acoes.extend(desenhar_painel_chamada(ui, c));
    }
    acoes
}
