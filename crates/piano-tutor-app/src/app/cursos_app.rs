//! Os Cursos no app (M4): liga o estado dos Cursos, o professor falante e a Chamada e resposta
//! ao laço por quadro, às notas do aluno e ao motor de som.
//!
//! - [`AppPianoTutor::atualizar_cursos`] roda a cada `tick` (sem janela): lê o `mpv`, a
//!   instalação, a prática do Exercício de Curso e o exercício de fábrica, faz o professor
//!   dizer as falas (aprovadas, e as não revisadas se a preferência deixar) e anda a Chamada e resposta;
//! - [`AppPianoTutor::nota_para_cursos`] entrega a nota do aluno à Chamada (quando há) ou à
//!   prática do Exercício de Curso;
//! - [`AppPianoTutor::ao_mudar_de_rota`] encerra o `mpv`, a voz e a Chamada ao sair da tela.

use super::*;
use crate::arvore_curso::{self, DestinoCurso, TelaDaAula, achar_licao};
use crate::chamada_app::{OrigemChamada, SaidaChamada, chamadas_da_partitura, chamadas_de_fabrica};
use crate::cursos::{EventoFabrica, EventoPratica, Mensagem, mao_para_partitura};
use crate::professor_falante::Momento;
use crate::professor_por_aula::FalaPorAula;
use crate::tela_cursos::AcaoCursos;
use piano_tutor_core::NotaMidi;
use piano_tutor_core::comparador::EventoEsperado;

/// Folga entre pedir o trecho do professor e a primeira nota soar.
const FOLGA_DO_PROFESSOR_NS: u64 = 30_000_000;

impl AppPianoTutor {
    fn agora_s(&self) -> f64 {
        self.som.agora_ns() as f64 / 1e9
    }

    /// Roteiro de fábrica com a revisão do Chico aplicada; sem ela (ou com erro), o embutido.
    fn roteiro_da_fabrica(&self) -> Option<crate::professor_falante::Roteiro> {
        self.pasta_dados
            .as_deref()
            .and_then(|d| crate::revisao::roteiro_de_fabrica_revisado(d).ok())
    }

    /// Um passo por quadro dos Cursos, do professor e da Chamada e resposta.
    pub(super) fn atualizar_cursos(&mut self) {
        let agora_s = self.agora_s();
        self.acompanhar_aula_vista();
        for ev in self.cursos.atualizar() {
            match ev {
                EventoPratica::Passo(i) => {
                    self.professor.dizer(Momento::Passo, Some(i), false);
                }
                EventoPratica::FimDeTrecho { limpo } => {
                    // Acerto e erro são comentários de trecho, nunca de nota.
                    let m = if limpo {
                        Momento::Acerto
                    } else {
                        Momento::Erro
                    };
                    self.professor.dizer(m, None, false);
                }
                EventoPratica::Concluida { .. } => {
                    self.professor.dizer(Momento::Depois, None, false);
                }
            }
        }
        if self.rota_atual == ROTA_EXERCICIOS {
            for ev in self.observador_fabrica.observar(&self.exercicios) {
                match ev {
                    EventoFabrica::Abriu(n) => {
                        let roteiro = self.roteiro_da_fabrica();
                        self.professor.abrir_fabrica(&n, roteiro);
                    }
                    EventoFabrica::Concluiu { sem_erros } => {
                        let m = if sem_erros {
                            Momento::Acerto
                        } else {
                            Momento::Erro
                        };
                        self.professor.dizer(m, None, false);
                        self.professor.dizer(Momento::Depois, None, false);
                    }
                }
            }
        }
        if let Some(mut c) = self.chamada.take() {
            if !c.concluida() {
                let s = c.quadro(agora_s, &mut self.professor);
                self.aplicar_saida_chamada(&mut c, s);
            }
            self.chamada = Some(c);
        }
        self.professor.atualizar(agora_s);
    }

    /// A nota do aluno (note-on) vai para a Chamada em andamento; sem ela, para a prática do
    /// Exercício de Curso. Fora das telas de Cursos e Exercícios não faz nada.
    pub(super) fn nota_para_cursos(&mut self, ligada: bool, nota: NotaMidi, instante_ns: u64) {
        if self.rota_atual != ROTA_CURSOS && self.rota_atual != ROTA_EXERCICIOS {
            return;
        }
        if let Some(mut c) = self.chamada.take() {
            if ligada && !c.concluida() {
                let s = c.nota_tocada(nota.numero(), instante_ns as f64 / 1e9, &mut self.professor);
                self.aplicar_saida_chamada(&mut c, s);
            }
            self.chamada = Some(c);
            return;
        }
        if self.rota_atual == ROTA_CURSOS {
            self.cursos.partitura.nota_tocada(ligada, nota, instante_ns);
            if ligada && self.cursos.player.is_some() {
                self.cursos.notas_do_aluno.push(nota.numero());
            }
        }
    }

    /// Ao trocar de rota: o que era dos Cursos ou do professor não continua em segundo plano.
    pub(super) fn ao_mudar_de_rota(&mut self, anterior: &str) {
        let atual = self.rota_atual.clone();
        if anterior == atual {
            return;
        }
        let eram_cursos = anterior == ROTA_CURSOS || anterior == ROTA_EXERCICIOS;
        if eram_cursos {
            self.parar_chamada();
            self.professor.fechar();
        }
        if anterior == ROTA_CURSOS {
            self.cursos.ao_sair_da_tela();
            self.cursos.partitura.parar(&mut self.som);
            self.cursos.partitura.limpar_pratica();
        }
        if atual == ROTA_EXERCICIOS {
            self.observador_fabrica.reiniciar();
        }
    }

    /// Corta a Chamada e resposta (e o som do professor) se houver.
    pub fn parar_chamada(&mut self) {
        if self.chamada.take().is_some() {
            self.professor.parar();
            self.som.panico();
        }
    }

    /// Toca os trechos do professor no canal de demonstração.
    fn tocar_trecho(&mut self, notas: &[EventoEsperado]) {
        let base = self.som.agora_ns().saturating_add(FOLGA_DO_PROFESSOR_NS);
        for e in notas {
            let Some(n) = NotaMidi::nova(e.midi) else {
                continue;
            };
            let ini = base.saturating_add((e.inicio_s.max(0.0) * 1e9) as u64);
            let dur = std::time::Duration::from_secs_f64(e.duracao_s.clamp(0.08, 10.0));
            self.som.demonstrar(&[n], ini, dur);
        }
    }

    fn aplicar_saida_chamada(&mut self, c: &mut ChamadaAtiva, s: SaidaChamada) {
        for t in &s.tocar {
            self.tocar_trecho(t);
        }
        if s.concluida.is_some() {
            if matches!(c.origem, OrigemChamada::Curso { .. }) {
                self.cursos.registrar_resultado(c.precisao_pct());
            }
            self.professor.dizer(Momento::Depois, None, false);
        }
    }

    fn comecar_chamada(
        &mut self,
        chamadas: Vec<piano_tutor_core::chamada_resposta::Chamada>,
        origem: OrigemChamada,
        titulo: String,
    ) -> Result<(), String> {
        self.parar_chamada();
        self.cursos.parar_professor();
        self.cursos.partitura.parar(&mut self.som);
        self.cursos.partitura.limpar_pratica();
        let mut c = ChamadaAtiva::nova(chamadas, origem, titulo, self.professor.com_voz())?;
        let s = c.iniciar(self.agora_s(), &mut self.professor);
        self.aplicar_saida_chamada(&mut c, s);
        self.chamada = Some(c);
        Ok(())
    }

    fn iniciar_chamada_do_curso(&mut self) {
        let Some(a) = &self.cursos.aberto else {
            return;
        };
        let origem = OrigemChamada::Curso {
            curso_id: a.curso_id.clone(),
            exercicio_id: a.exercicio.id.clone(),
        };
        let titulo = a.exercicio.titulo.clone();
        let esperados = self
            .cursos
            .partitura
            .esperados_para_chamada(mao_para_partitura(a.exercicio.mao));
        if let Err(e) = self.comecar_chamada(chamadas_da_partitura(&esperados), origem, titulo) {
            self.cursos.mensagem = Some(Mensagem::erro(e));
        }
    }

    fn iniciar_chamada_de_fabrica(&mut self) {
        let Some(ex) = self.exercicios.exercicio() else {
            return;
        };
        let (id, titulo) = (ex.id.clone(), ex.titulo.to_owned());
        let Some(chamadas) = chamadas_de_fabrica(ex) else {
            self.exercicios.mensagem =
                Some("Chamada e resposta só existe nos exercícios de acordes e intervalos.".into());
            return;
        };
        if let Err(e) =
            self.comecar_chamada(chamadas, OrigemChamada::Fabrica { exercicio: id }, titulo)
        {
            self.exercicios.mensagem = Some(e);
        }
    }

    /// Executa o que as telas de Cursos e Exercícios pediram.
    pub(super) fn executar_acoes_cursos(&mut self, ctx: &egui::Context, acoes: Vec<AcaoCursos>) {
        for a in acoes {
            match a {
                AcaoCursos::AbriuExercicio => {
                    self.parar_chamada();
                    if let Some(x) = &self.cursos.aberto {
                        let (licao, ex, roteiro) = (
                            x.licao_id.clone(),
                            x.exercicio.id.clone(),
                            x.roteiro.clone(),
                        );
                        self.professor.abrir(&licao, &ex, roteiro);
                    }
                }
                AcaoCursos::OuvirProfessor => {
                    self.parar_chamada();
                    self.professor.parar();
                    let _ = self.cursos.ouvir_professor();
                }
                AcaoCursos::IniciarChamadaCurso => self.iniciar_chamada_do_curso(),
                AcaoCursos::IniciarChamadaFabrica => self.iniciar_chamada_de_fabrica(),
                AcaoCursos::PararChamada => self.parar_chamada(),
                AcaoCursos::ProfessorFala(ligado) => self.definir_professor_da_aula(ligado),
                AcaoCursos::Dizer(texto) => {
                    self.professor.anunciar(&texto);
                }
                AcaoCursos::UsarNaoRevisado(usar) => {
                    self.professor.definir_usar_nao_revisado(usar);
                    self.cursos.usar_nao_revisado = usar;
                    // Desligou com um exercício não revisado aberto: ele deixa de valer.
                    if !usar
                        && self
                            .cursos
                            .aberto
                            .as_ref()
                            .is_some_and(|a| a.exercicio.nao_revisado())
                    {
                        self.parar_chamada();
                        self.professor.fechar();
                        self.cursos.fechar_exercicio();
                    }
                }
                AcaoCursos::IrParaFabrica(i) => {
                    if self.exercicios.selecionar(i) {
                        abrir(ctx, ROTA_EXERCICIOS);
                    }
                }
            }
        }
    }
}

/// A Aula (ou Lição, no Curso de fábrica) a que o "Professor fala" se refere agora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AulaDoProfessor {
    pub curso: String,
    pub licao: String,
    /// A Aula traz o vídeo do próprio tutor (então o professor falante começa desligado).
    pub tem_video_do_tutor: bool,
}

impl AppPianoTutor {
    // --- menu, trilha e rotas ---------------------------------------------------------------

    /// O item "Cursos" do menu lateral: abre a Ficha e leva a Árvore do Curso escolhido.
    pub(super) fn item_cursos(&self) -> ItemNavegacao {
        let curso = self.cursos.curso_selecionado();
        let vazio = crate::cursos::ProgressoCurso::default();
        let vistas_vazias = crate::aula_vista::AulasVistas::default();
        let progresso = self.cursos.progresso_de(&curso.id).unwrap_or(&vazio);
        arvore_curso::item_cursos(
            curso,
            progresso,
            self.cursos.usar_nao_revisado,
            &self.exercicios,
            if self.aulas_vistas_curso.as_deref() == Some(curso.id.as_str()) {
                &self.aulas_vistas
            } else {
                &vistas_vazias
            },
        )
    }

    // --- Aula vista ---------------------------------------------------------------------------

    /// O Curso e a Aula de uma rota de Aula de Curso de tutor (a Lição de fábrica não tem).
    pub(super) fn aula_do_menu(&self, rota: &str) -> Option<(String, String)> {
        match DestinoCurso::de_rota(rota)? {
            DestinoCurso::Aula {
                curso,
                secao: Some(_),
                licao,
            } => Some((curso, licao)),
            _ => None,
        }
    }

    /// Lê do perfil a Aula vista do Curso, se o cache é de outro.
    fn carregar_aulas_vistas(&mut self, curso: &str) {
        if self.aulas_vistas_curso.as_deref() == Some(curso) {
            return;
        }
        self.gravar_aulas_vistas();
        self.aulas_vistas = crate::aula_vista::AulasVistas::de_texto(&ler_secao(
            &self.banco,
            &secoes::aulas_vistas(curso),
        ));
        self.aulas_vistas_curso = Some(curso.to_owned());
    }

    /// Grava o que está pendente da Aula vista.
    pub(super) fn gravar_aulas_vistas(&mut self) {
        if !self.aulas_vistas_sujas {
            return;
        }
        self.aulas_vistas_sujas = false;
        if let Some(curso) = self.aulas_vistas_curso.clone() {
            self.gravar_secao(
                &secoes::aulas_vistas(&curso),
                &self.aulas_vistas.para_texto(),
            );
        }
    }

    /// A cada quadro: soma o tempo realmente tocado do vídeo da Aula aberta no Player. Busca,
    /// pulo e pausa não contam. Grava ao pausar, ao sair da Aula e a cada 5 s tocando.
    pub(super) fn acompanhar_aula_vista(&mut self) {
        let curso = self.cursos.curso_selecionado().id.clone();
        self.carregar_aulas_vistas(&curso);
        let amostra = self.cursos.player.as_ref().and_then(|p| {
            p.amostra_de_reproducao()
                .map(|(pos, dur, tocando)| (p.licao_id.clone(), pos, dur, tocando))
        });
        let Some((licao, pos, duracao, tocando)) = amostra else {
            self.cronometro_aula.zerar();
            self.cronometro_chave = None;
            self.gravar_aulas_vistas();
            return;
        };
        let chave = (curso.clone(), licao.clone());
        if self.cronometro_chave.as_ref() != Some(&chave) {
            self.gravar_aulas_vistas();
            self.cronometro_aula.zerar();
            self.cronometro_chave = Some(chave);
        }
        let delta = self.cronometro_aula.passo(pos, tocando);
        if self.aulas_vistas.acrescentar(&licao, delta, duracao) && delta > 0.0 {
            self.aulas_vistas_sujas = true;
        }
        let agora = self.agora_s();
        if self.aulas_vistas_sujas && (!tocando || agora - self.aulas_vistas_gravadas_em >= 5.0) {
            self.aulas_vistas_gravadas_em = agora;
            self.gravar_aulas_vistas();
        }
    }

    /// Marca ou desmarca à mão e grava já.
    pub(super) fn marcar_aula(
        &mut self,
        curso: &str,
        licao: &str,
        marca: crate::aula_vista::Marca,
    ) {
        self.carregar_aulas_vistas(curso);
        if self.aulas_vistas.definir_marca(licao, Some(marca)) {
            self.aulas_vistas_sujas = true;
            self.gravar_aulas_vistas();
        }
    }

    /// O menu de contexto de uma Aula no menu lateral.
    pub(super) fn desenhar_menu_da_aula(&mut self, ui: &mut egui::Ui, rota: &str) {
        let Some((curso, licao)) = self.aula_do_menu(rota) else {
            return;
        };
        let marca = if self.aulas_vistas_curso.as_deref() == Some(curso.as_str()) {
            self.aulas_vistas.marca(&licao)
        } else {
            None
        };
        for (acao, habilitada) in crate::aula_vista::acoes_do_menu(marca) {
            if ui
                .add_enabled(habilitada, egui::Button::new(acao.rotulo()))
                .clicked()
            {
                self.marcar_aula(&curso, &licao, acao.marca());
                ui.close();
            }
        }
    }

    /// Início › Curso › Seção › Aula › Exercício (Início › Curso › Lição › Exercício na fábrica).
    pub(super) fn trilha_de_curso(&self, destino: &DestinoCurso) -> Vec<Elo> {
        let curso = destino
            .curso()
            .and_then(|id| self.cursos.cursos.iter().find(|c| c.id == id))
            .or_else(|| {
                destino
                    .curso()
                    .is_none()
                    .then(|| self.cursos.curso_selecionado())
            });
        let mut elos = vec![Elo::link("Início", ROTA_INICIO)];
        elos.extend(
            arvore_curso::trilha(curso, &self.exercicios, destino)
                .into_iter()
                .map(|e| match e.rota {
                    Some(r) => Elo::link(e.rotulo, r.as_str()),
                    None => Elo::texto(e.rotulo),
                }),
        );
        elos
    }

    /// `texto` como rota a abrir, se o app a conhece e, sendo de um Curso, ele ainda a tem.
    pub(super) fn rota_existente(&self, texto: &str) -> Option<String> {
        let rota = rota_lembrada(texto)?;
        match DestinoCurso::de_rota(&rota) {
            Some(d) if !arvore_curso::destino_existe(&self.cursos.cursos, &self.exercicios, &d) => {
                None
            }
            _ => Some(rota),
        }
    }

    /// A rota do Exercício que `PIANO_TUTOR_PLAYER=<curso>/<lição>/<exercício>[/editar]` pede.
    pub(super) fn rota_do_ambiente_do_player(&self) -> Option<String> {
        let pedido = std::env::var("PIANO_TUTOR_PLAYER").ok()?;
        let mut partes = pedido.split('/');
        let (curso, licao, exercicio) = (partes.next()?, partes.next()?, partes.next()?);
        let c = self.cursos.cursos.iter().find(|c| c.id == curso)?;
        let secao = c
            .arvore
            .iter()
            .find(|s| s.licoes.iter().any(|l| l.id == licao))?;
        self.rota_existente(
            &DestinoCurso::Exercicio {
                curso: curso.to_owned(),
                secao: Some(secao.id.clone()),
                licao: licao.to_owned(),
                exercicio: exercicio.to_owned(),
            }
            .rota(),
        )
    }

    /// A rota que o perfil guarda para a próxima abertura: a tela aberta; de dentro de um Curso,
    /// a Seção (o app não abre um vídeo sozinho ao ser aberto).
    pub(super) fn rota_para_lembrar(&self) -> Option<String> {
        let completa = tela_da_rota(&self.rota_completa) == self.rota_atual;
        let texto = if completa {
            self.rota_completa.as_str()
        } else {
            self.rota_atual.as_str()
        };
        let texto = DestinoCurso::de_rota(texto)
            .map_or_else(|| texto.to_owned(), |d| d.para_lembrar().rota());
        rota_lembrada(&texto)
    }

    // --- abrir a rota de um Curso -----------------------------------------------------------

    /// Fecha o que a Aula de tutor aberta mantinha: Player, Exercício, Chamada, voz e partitura.
    pub(super) fn fechar_aula_de_tutor(&mut self) {
        if self.cursos.aberto.is_none() && self.cursos.player.is_none() {
            return;
        }
        self.parar_chamada();
        self.professor.fechar();
        self.cursos.partitura.parar(&mut self.som);
        self.cursos.partitura.limpar_pratica();
        self.cursos.fechar_exercicio();
        crate::tela_player_aula::fechar_player(&mut self.cursos);
    }

    /// Abre o que a rota inteira (`rota_completa`) pede: escolhe o Curso, fecha o que estava
    /// aberto e abre a Aula ou o Exercício (a Ficha e a Seção só fecham).
    pub(super) fn abrir_destino_de_curso(&mut self, ctx: &egui::Context) {
        let Some(destino) = DestinoCurso::de_rota(&self.rota_completa) else {
            return;
        };
        if let Some(id) = destino.curso() {
            if !self.cursos.cursos.iter().any(|c| c.id == id) {
                self.fechar_aula_de_tutor();
                self.cursos.mensagem = Some(Mensagem::erro(format!(
                    "O Curso «{id}» não está instalado."
                )));
                return;
            }
            self.cursos.selecionar_por_id(id);
        }
        match &destino {
            DestinoCurso::Ficha | DestinoCurso::Secao { .. } => self.fechar_aula_de_tutor(),
            DestinoCurso::Aula { curso, licao, .. } if curso == crate::cursos::ID_FABRICA => {
                self.fechar_aula_de_tutor();
                self.abrir_licao_de_fabrica(licao);
            }
            DestinoCurso::Exercicio {
                curso, exercicio, ..
            } if curso == crate::cursos::ID_FABRICA => {
                self.fechar_aula_de_tutor();
                self.abrir_exercicio_de_fabrica(exercicio);
            }
            DestinoCurso::Aula { licao, .. } => self.abrir_aula_de_tutor(ctx, licao, None),
            DestinoCurso::Exercicio {
                licao, exercicio, ..
            } => self.abrir_aula_de_tutor(ctx, licao, Some(exercicio)),
        }
        self.sincronizar_professor_da_aula();
    }

    fn abrir_licao_de_fabrica(&mut self, licao: &str) {
        let Some(li) = self.exercicios.posicao_licao(licao) else {
            return;
        };
        // Já num Exercício dela: fica onde está.
        if self.exercicios.exercicio().is_some_and(|x| x.licao == li) {
            return;
        }
        let antes = self.exercicios.indice();
        self.exercicios.abrir_licao(li);
        if self.exercicios.indice() != antes {
            self.parar_chamada();
        }
    }

    fn abrir_exercicio_de_fabrica(&mut self, exercicio: &str) {
        let Some(i) = self.exercicios.posicao(exercicio) else {
            return;
        };
        let antes = self.exercicios.indice();
        if !self.exercicios.selecionar(i) {
            self.exercicios.mensagem = self.exercicios.motivo_bloqueio(i);
            return;
        }
        if self.exercicios.indice() != antes {
            self.parar_chamada();
        }
    }

    /// O primeiro Exercício que o aluno pode abrir na Aula `licao` do Curso escolhido.
    fn primeiro_exercicio_da_aula(&self, licao: &str) -> Option<String> {
        achar_licao(self.cursos.curso_selecionado(), licao)
            .and_then(|l| l.visiveis(self.cursos.usar_nao_revisado).next())
            .map(|x| x.id.clone())
    }

    fn abrir_aula_de_tutor(&mut self, ctx: &egui::Context, licao: &str, exercicio: Option<&str>) {
        let Some((tela, n)) = crate::tela_cursos::tela_da_aula(&self.cursos, licao) else {
            self.fechar_aula_de_tutor();
            return;
        };
        self.sincronizar_professor_da_aula();
        // Com o Player já aberto nesta Aula, só leva o vídeo ao trecho.
        let com_player = matches!(tela, TelaDaAula::Player | TelaDaAula::Video);
        let reposicionado = com_player
            && crate::tela_player_aula::posicionar_player(&mut self.cursos, licao, exercicio);
        if !reposicionado {
            self.fechar_aula_de_tutor();
        }
        // O Exercício pedido (ou, na Aula sem vídeo, o primeiro) abre na partitura.
        let primeiro = self.primeiro_exercicio_da_aula(licao);
        let a_abrir = match (exercicio, tela) {
            (Some(x), _) => Some(x.to_owned()),
            (None, TelaDaAula::PartituraETeclado) => primeiro.clone(),
            (None, _) => None,
        };
        if let Some(x) = &a_abrir
            && self.cursos.abrir_exercicio(licao, x).is_ok()
        {
            self.executar_acoes_cursos(ctx, vec![AcaoCursos::AbriuExercicio]);
        }
        if com_player && !reposicionado {
            crate::tela_player_aula::abrir_player(&mut self.cursos, licao, exercicio);
            // O vídeo não abriu: a Aula cai para a partitura, já no primeiro Exercício.
            if self.cursos.player.is_none() && a_abrir.is_none() && n > 0 {
                // Abrir o Exercício limpa o aviso do vídeo: ele continua à vista.
                let aviso = self.cursos.aviso_video.clone();
                if let Some(x) = &primeiro
                    && self.cursos.abrir_exercicio(licao, x).is_ok()
                {
                    self.executar_acoes_cursos(ctx, vec![AcaoCursos::AbriuExercicio]);
                }
                self.cursos.aviso_video = aviso;
            }
        }
    }

    // --- Professor fala por Aula ------------------------------------------------------------

    /// A Aula (ou Lição de fábrica) a que o "Professor fala" se refere agora, se há uma.
    pub(super) fn aula_aberta(&self) -> Option<AulaDoProfessor> {
        match self.rota_atual.as_str() {
            ROTA_CURSOS => {
                let (DestinoCurso::Aula { curso, licao, .. }
                | DestinoCurso::Exercicio { curso, licao, .. }) =
                    DestinoCurso::de_rota(&self.rota_completa)?
                else {
                    return None;
                };
                let c = self.cursos.cursos.iter().find(|c| c.id == curso)?;
                let l = achar_licao(c, &licao)?;
                Some(AulaDoProfessor {
                    curso,
                    licao,
                    tem_video_do_tutor: arvore_curso::tem_video_do_tutor(l),
                })
            }
            ROTA_EXERCICIOS => {
                let l = self.exercicios.licao_atual()?;
                Some(AulaDoProfessor {
                    curso: crate::cursos::ID_FABRICA.to_owned(),
                    licao: l.id.clone(),
                    tem_video_do_tutor: false,
                })
            }
            _ => None,
        }
    }

    fn fala_por_aula(&self, curso: &str) -> FalaPorAula {
        FalaPorAula::de_texto(&ler_secao(&self.banco, &secoes::professor_fala(curso)))
    }

    /// Ao abrir uma Aula (ou trocar de Lição na fábrica), põe o "Professor fala" no que o perfil
    /// guarda para ela ou, sem escolha, no valor inicial (desligado se ela tem o vídeo do tutor).
    pub(super) fn sincronizar_professor_da_aula(&mut self) {
        let atual = self.aula_aberta();
        let chave = atual.as_ref().map(|a| (a.curso.clone(), a.licao.clone()));
        if chave == self.aula_do_professor {
            return;
        }
        self.aula_do_professor = chave;
        if let Some(a) = atual {
            let ligado = self
                .fala_por_aula(&a.curso)
                .valor(&a.licao, a.tem_video_do_tutor);
            self.professor.aplicar_ligado(ligado);
        }
    }

    /// O aluno liga ou desliga o "Professor fala": vale já e fica salvo para esta Aula no perfil
    /// ativo.
    pub(super) fn definir_professor_da_aula(&mut self, ligado: bool) {
        self.professor.aplicar_ligado(ligado);
        let Some(a) = self.aula_aberta() else {
            return;
        };
        let mut f = self.fala_por_aula(&a.curso);
        if f.definir(&a.licao, ligado) {
            self.gravar_secao(&secoes::professor_fala(&a.curso), &f.para_texto());
        }
        self.aula_do_professor = Some((a.curso, a.licao));
    }

    /// Os controles da Aula aberta: a caixa "Professor fala" (por Aula, ou por Lição no Curso
    /// de fábrica). Sem Aula aberta não desenha nada.
    ///
    /// A casca a desenha à direita da trilha (`AppCasca::desenhar_controles_da_trilha`).
    pub fn desenhar_controles_da_aula(&mut self, ui: &mut egui::Ui) {
        if self.aula_aberta().is_none() {
            return;
        }
        let mut ligado = self.professor.ligado();
        if ui
            .checkbox(&mut ligado, "Professor fala")
            .on_hover_text(
                "Liga ou desliga a voz do professor e o texto das falas nesta Aula. Começa \
                 desligado se a Aula tem o vídeo do tutor. Fica salvo por Aula, no perfil.",
            )
            .changed()
        {
            self.definir_professor_da_aula(ligado);
        }
        if self.professor.falando() {
            ui.label(egui::RichText::new("falando…").weak());
        }
    }

    // --- seletor de Curso -------------------------------------------------------------------

    /// A caixa de escolha do Curso (fábrica e tutores, com o selo de confiança): troca o Curso
    /// ativo e o grava no perfil.
    ///
    /// A casca o desenha no topo do grupo Cursos (`AppCasca::desenhar_topo_do_grupo`), também
    /// dentro das Seções nos Submenus.
    pub fn desenhar_seletor_de_curso(&mut self, ui: &mut egui::Ui) {
        let atual = self.cursos.indice_selecionado();
        let opcoes: Vec<(String, String)> = self
            .cursos
            .cursos
            .iter()
            .map(|c| {
                (
                    arvore_curso::texto_do_curso_no_seletor(c),
                    format!("Autor: {}", c.autor),
                )
            })
            .collect();
        let mut escolhido = None;
        ui.horizontal(|ui| {
            ui.label("Curso:");
            // A largura é a que sobra no menu lateral (o usuário a define); o texto escolhido
            // trunca com "…" em vez de alargar o painel.
            let largura = ui.available_width().max(60.0);
            egui::ComboBox::from_id_salt("seletor-de-curso")
                .selected_text(opcoes[atual.min(opcoes.len() - 1)].0.as_str())
                .width(largura)
                .truncate()
                .show_ui(ui, |ui| {
                    // Com vários Cursos, uma caixa de pesquisa filtra a lista pelo nome ou autor.
                    let id_filtro = egui::Id::new("seletor-de-curso-filtro");
                    let mut filtro: String =
                        ui.data_mut(|d| d.get_temp(id_filtro).unwrap_or_default());
                    if arvore_curso::seletor_tem_pesquisa(opcoes.len()) {
                        ui.add(
                            egui::TextEdit::singleline(&mut filtro)
                                .hint_text("Pesquisar Curso…")
                                .desired_width(f32::INFINITY),
                        );
                        ui.data_mut(|d| d.insert_temp(id_filtro, filtro.clone()));
                        ui.separator();
                    }
                    for (i, (texto, dica)) in opcoes.iter().enumerate() {
                        if !arvore_curso::curso_casa_com_pesquisa(texto, dica, &filtro) {
                            continue;
                        }
                        if ui
                            .selectable_label(i == atual, texto)
                            .on_hover_text(dica)
                            .clicked()
                        {
                            escolhido = Some(i);
                        }
                    }
                });
        });
        ui.add_space(4.0);
        if let Some(i) = escolhido.filter(|i| *i != atual) {
            self.cursos.selecionar(i);
            self.fechar_aula_de_tutor();
            self.gravar_retratos();
            if self.rota_completa != ROTA_CURSOS {
                abrir(ui.ctx(), ROTA_CURSOS);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    //! Os Cursos no app, sem janela (relógio manual, som falso, voz falsa e `mpv` falso) e a
    //! tela desenhada num `egui::Context` sintético. Nada executa `mpv` nem `piper`.
    use super::*;
    use crate::cursos::apoio_testes::{ID_CURSO, instalar_sintetico};
    use crate::mpv::apoio_testes::{ExecutorFalso, midia_falsa};
    use crate::professor_falante::{Voz, VozFalsa, roteiro_de_fabrica};
    use crate::som::apoio_testes::{MotorDeTeste, servico_pronto};
    use bancada_casca::Casca;
    use bancada_casca::egui::{Context, Event, RawInput, Rect, pos2, vec2};
    use piano_tutor_audio::sintetizador::RegistroFalso;
    use piano_tutor_core::chamada_resposta::Estado;
    use piano_tutor_midi::RelogioManual;
    use std::time::Duration;

    struct Bancada {
        app: AppPianoTutor,
        relogio: RelogioManual,
        motor: MotorDeTeste,
        voz: VozFalsa,
        mpv: ExecutorFalso,
        _dados: tempfile::TempDir,
    }

    fn bancada(com_curso: bool) -> Bancada {
        let dados = tempfile::tempdir().expect("dados");
        if com_curso {
            instalar_sintetico(dados.path(), None);
        }
        let relogio = RelogioManual::novo();
        let comum: Arc<dyn Relogio> = Arc::new(relogio.clone());
        let (som, motor) = servico_pronto(Arc::clone(&comum));
        let mut app = AppPianoTutor::com_dispositivos(Dispositivos {
            fonte_midi: Box::new(FonteFalsa::nova(Vec::<String>::new())),
            relogio: comum,
            som,
            pasta_sessoes: Some(dados.path().join("sessoes")),
            baixador_sf2: None,
        });
        let voz = VozFalsa::nova();
        app.professor.trocar_voz(Box::new(voz.clone()));
        let (midia, mpv) = midia_falsa();
        app.cursos.midia = midia;
        Bancada {
            app,
            relogio,
            motor,
            voz,
            mpv,
            _dados: dados,
        }
    }

    impl Bancada {
        /// Avança `s` segundos em passos de 20 ms; a voz falsa "termina" a fala na hora.
        fn andar(&mut self, s: f64) {
            for _ in 0..(s / 0.02).round() as usize {
                if self.voz.falando() {
                    self.voz.terminar_a_fala();
                }
                self.relogio.avancar(Duration::from_millis(20));
                self.app.tick();
            }
        }

        fn abrir_curso(&mut self, exercicio: &str) {
            self.app.rota_atual = ROTA_CURSOS.to_owned();
            self.app.cursos.selecionar(1);
            self.app
                .cursos
                .abrir_exercicio("s03-a14", exercicio)
                .expect("abre");
            self.app
                .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::AbriuExercicio]);
        }

        fn tocadas(&self) -> Vec<(u8, f64)> {
            self.motor.renderizar(48_000 * 60, 0);
            self.motor
                .registro()
                .iter()
                .filter_map(|r| match *r {
                    RegistroFalso::Ligada { frame, nota, .. } => {
                        Some((nota, frame as f64 / 48_000.0))
                    }
                    _ => None,
                })
                .collect()
        }
    }

    const ROTEIRO_REVISADO: &str = r#"
[[falas]]
id = "fabrica-ex08-antes"
estado = "aprovada"
"#;

    #[test]
    fn exercicio_de_curso_o_professor_diz_antes_passo_e_depois_so_as_aprovadas() {
        let mut b = bancada(true);
        b.abrir_curso("cinco-notas");
        b.andar(0.1);
        assert_eq!(
            b.voz.pedidos(),
            ["Vamos tocar as cinco notas."],
            "só a aprovada; a hipótese fica calada"
        );
        assert_eq!(
            b.app.professor.legenda(),
            Some("Vamos tocar as cinco notas.")
        );
        // Praticar: ao chegar na nota 4 diz o passo; ao terminar, o acerto e o depois.
        let agora = b.app.som.agora_ns();
        b.app.cursos.partitura.iniciar_pratica(agora);
        let notas = [60u8, 62, 64, 65, 67, 69, 71, 72];
        for i in 0..16 {
            b.andar(0.1);
            let n = NotaMidi::nova(notas[i % 8]).expect("nota");
            let t = b.app.som.agora_ns();
            b.app.nota_para_cursos(true, n, t);
        }
        b.andar(0.5);
        let ditas = b.voz.pedidos();
        assert!(ditas.contains(&"Agora o Sol.".to_owned()), "{ditas:?}");
        assert!(
            ditas.contains(&"Muito bem.".to_owned()) || ditas.contains(&"Isso mesmo.".to_owned()),
            "{ditas:?}"
        );
        assert_eq!(
            ditas.last().map(String::as_str),
            Some("Terminamos este exercício.")
        );
        assert!(b.app.cursos.progresso(ID_CURSO).concluido("cinco-notas"));
        // Desligando o professor ele cala e nada novo é dito.
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::ProfessorFala(false)]);
        let n = b.voz.pedidos().len();
        b.app.cursos.partitura.limpar_pratica();
        let agora = b.app.som.agora_ns();
        b.app.cursos.partitura.iniciar_pratica(agora);
        b.andar(0.5);
        assert_eq!(b.voz.pedidos().len(), n);
    }

    #[test]
    fn nao_revisado_abre_e_toca_com_a_preferencia_ligada_e_fecha_ao_desligar() {
        let mut b = bancada(true);
        assert!(b.app.cursos.usar_nao_revisado && b.app.professor.usar_nao_revisado());
        b.abrir_curso("ainda-hipotese");
        b.andar(0.1);
        let a = b.app.cursos.aberto.as_ref().expect("aberto");
        assert!(a.exercicio.nao_revisado(), "a tela mostra o selo");
        // O "antes" da lição tem uma aprovada e uma hipótese: a aprovada tem prioridade.
        assert_eq!(b.voz.pedidos(), ["Vamos tocar as cinco notas."]);
        assert!(!b.app.professor.legenda_nao_revisada());
        // Pratica de fato: a partitura carregou e aceita notas.
        let agora = b.app.som.agora_ns();
        b.app.cursos.partitura.iniciar_pratica(agora);
        b.andar(0.2);
        // Desligar fecha o exercício não revisado e o professor deixa de usá-lo.
        b.app.executar_acoes_cursos(
            &Context::default(),
            vec![AcaoCursos::UsarNaoRevisado(false)],
        );
        assert!(b.app.cursos.aberto.is_none());
        assert!(!b.app.cursos.usar_nao_revisado && !b.app.professor.usar_nao_revisado());
        assert!(
            b.app
                .cursos
                .abrir_exercicio("s03-a14", "em-revisao")
                .is_err()
        );
        assert!(
            b.app
                .cursos
                .abrir_exercicio("s03-a14", "cinco-notas")
                .is_ok()
        );
        // Rejeitado, nunca; ligando de novo, os não revisados voltam.
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::UsarNaoRevisado(true)]);
        assert!(
            b.app
                .cursos
                .abrir_exercicio("s03-a14", "rejeitado")
                .is_err()
        );
        assert!(
            b.app
                .cursos
                .abrir_exercicio("s03-a14", "em-revisao")
                .is_ok()
        );
        // A preferência está gravada: um professor novo, na mesma pasta, a lê.
        let dados = b.app.pasta_dados.clone().expect("dados");
        b.app.executar_acoes_cursos(
            &Context::default(),
            vec![AcaoCursos::UsarNaoRevisado(false)],
        );
        let novo = AppPianoTutor::com_dispositivos(Dispositivos {
            fonte_midi: Box::new(FonteFalsa::nova(Vec::<String>::new())),
            relogio: Arc::new(RelogioManual::novo()),
            som: servico_pronto(Arc::new(RelogioManual::novo())).0,
            pasta_sessoes: Some(dados.join("sessoes")),
            baixador_sf2: None,
        });
        assert!(!novo.professor.usar_nao_revisado());
        assert!(
            !novo.cursos.usar_nao_revisado,
            "o estado dos Cursos acompanha"
        );
    }

    #[test]
    fn professor_comenta_erro_so_ao_fim_do_trecho_nunca_a_cada_nota() {
        let mut b = bancada(true);
        b.abrir_curso("cinco-notas");
        b.andar(0.1);
        let antes = b.voz.pedidos().len();
        let agora = b.app.som.agora_ns();
        b.app.cursos.partitura.iniciar_pratica(agora);
        // Nota errada isolada: só o retorno visual, nenhuma fala.
        b.andar(0.1);
        let t = b.app.som.agora_ns();
        b.app
            .nota_para_cursos(true, NotaMidi::nova(61).expect("nota"), t);
        b.andar(0.5);
        assert_eq!(b.voz.pedidos().len(), antes, "{:?}", b.voz.pedidos());
        // Toca as 4 primeiras notas certas e chega ao começo da próxima frase (passo 4): o
        // trecho acabou com erro, então vem o comentário de erro, depois a fala do passo.
        let notas = [60u8, 62, 64, 65, 67];
        for n in notas {
            b.andar(0.1);
            let t = b.app.som.agora_ns();
            b.app
                .nota_para_cursos(true, NotaMidi::nova(n).expect("nota"), t);
        }
        b.andar(1.0);
        let ditas = b.voz.pedidos();
        assert_eq!(
            &ditas[antes..],
            ["Calma, confira a nota.", "Agora o Sol."],
            "{ditas:?}"
        );
    }

    #[test]
    fn chamada_e_resposta_de_ponta_a_ponta_voz_som_notas_e_progresso() {
        let mut b = bancada(true);
        b.abrir_curso("ida-e-volta");
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::IniciarChamadaCurso]);
        let c = b.app.chamada.as_ref().expect("chamada");
        assert_eq!(c.texto_do_estado(), "Ouça…");
        let anuncio = c.anuncio.clone().expect("anúncio");
        assert!(anuncio.contains("Frase 1"), "{anuncio}");
        assert!(
            b.voz.pedidos().contains(&anuncio),
            "o professor disse o anúncio"
        );

        let esperados = b.app.cursos.partitura.esperados_para_chamada(None);
        assert_eq!(esperados.len(), 16);
        // 8 notas por frase (2 compassos), no andamento da partitura.
        let frase1: Vec<(u8, f64)> = esperados[..8]
            .iter()
            .map(|e| (e.midi, e.inicio_s - esperados[0].inicio_s))
            .collect();
        let frase2: Vec<(u8, f64)> = esperados[8..]
            .iter()
            .map(|e| (e.midi, e.inicio_s - esperados[8].inicio_s))
            .collect();

        for (n_frase, frase) in [frase1, frase2].into_iter().enumerate() {
            // Espera a vez do aluno (anúncio, professor tocando e folga).
            let mut quadros = 0;
            while b.app.chamada.as_ref().map(ChamadaAtiva::estado) != Some(Estado::AguardandoAluno)
            {
                b.andar(0.02);
                quadros += 1;
                assert!(
                    quadros < 2000,
                    "nunca chegou a vez do aluno (frase {n_frase})"
                );
            }
            assert_eq!(
                b.app.chamada.as_ref().map(ChamadaAtiva::texto_do_estado),
                Some("Sua vez".to_owned())
            );
            // O aluno repete a frase nos mesmos tempos.
            let inicio = b.app.som.agora_ns();
            for (midi, dt) in &frase {
                let alvo = inicio + (dt * 1e9) as u64;
                while b.app.som.agora_ns() < alvo {
                    b.andar(0.02);
                }
                let n = NotaMidi::nova(*midi).expect("nota");
                let t = b.app.som.agora_ns();
                b.app.nota_para_cursos(true, n, t);
            }
            b.andar(1.0);
            let f = b.app.chamada.as_ref().and_then(|c| c.feedback.clone());
            assert!(
                f.as_ref().is_some_and(|f| f.acertou),
                "frase {n_frase}: {f:?}"
            );
            b.andar(3.0);
        }
        let c = b.app.chamada.as_ref().expect("chamada");
        assert!(c.concluida());
        assert_eq!(c.resumo().acertadas(), 2);
        assert_eq!(c.texto_do_estado(), "Fim: 2 de 2 chamadas certas");
        // Progresso do Curso gravado e o `depois` dito.
        assert!(b.app.cursos.progresso(ID_CURSO).concluido("ida-e-volta"));
        assert_eq!(
            b.voz.pedidos().last().map(String::as_str),
            Some("Terminamos este exercício.")
        );
        // O professor tocou as duas frases no motor: 16 notas, na ordem da partitura.
        let ligadas = b.tocadas();
        let do_professor: Vec<u8> = ligadas.iter().map(|(n, _)| *n).collect();
        // As notas do aluno entram pelo MIDI (não passam por aqui): só o professor, 2 frases.
        assert_eq!(
            do_professor,
            [
                60, 62, 64, 65, 67, 69, 71, 72, 60, 62, 64, 65, 67, 69, 71, 72
            ],
            "as duas frases tocadas pelo professor, na ordem da partitura"
        );
    }

    #[test]
    fn errar_na_chamada_mostra_tente_de_novo_e_o_professor_repete_o_trecho() {
        let mut b = bancada(true);
        b.abrir_curso("ida-e-volta");
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::IniciarChamadaCurso]);
        let mut quadros = 0;
        while b.app.chamada.as_ref().map(ChamadaAtiva::estado) != Some(Estado::AguardandoAluno) {
            b.andar(0.02);
            quadros += 1;
            assert!(quadros < 2000);
        }
        // Uma nota errada e silêncio.
        let t = b.app.som.agora_ns();
        b.app
            .nota_para_cursos(true, NotaMidi::nova(61).expect("nota"), t);
        b.andar(2.2);
        let c = b.app.chamada.as_ref().expect("chamada");
        assert_eq!(c.texto_do_estado(), "[X] Tente de novo (2/3)");
        assert!(!c.concluida());
        // Passada a pausa, o professor toca a frase de novo (16 notas: 2 vezes as 8 da frase 1).
        b.andar(4.0);
        let n_professor = b.tocadas().len();
        assert!(n_professor >= 16, "{n_professor}");
        // Sair da tela corta a Chamada.
        b.app.rota_atual = ROTA_INICIO.to_owned();
        b.app.ao_mudar_de_rota(ROTA_CURSOS);
        assert!(b.app.chamada.is_none());
    }

    #[test]
    fn chamada_sem_voz_instalada_usa_a_estimativa_e_ainda_chega_a_vez_do_aluno() {
        let mut b = bancada(true);
        b.app
            .professor
            .trocar_voz(Box::new(crate::professor_falante::VozMuda::nova()));
        b.abrir_curso("ida-e-volta");
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::IniciarChamadaCurso]);
        assert!(
            b.app
                .professor
                .aviso_de_voz()
                .expect("aviso")
                .contains("Piper")
        );
        let mut quadros = 0;
        while b.app.chamada.as_ref().map(ChamadaAtiva::estado) != Some(Estado::AguardandoAluno) {
            b.andar(0.02);
            quadros += 1;
            assert!(quadros < 3000, "travou no anúncio sem voz");
        }
        assert!(
            b.app
                .professor
                .legenda()
                .is_some_and(|l| l.contains("Frase 1"))
        );
    }

    #[test]
    fn ouvir_o_professor_para_ao_sair_da_tela_e_nao_trava_sem_mpv() {
        let mut b = bancada(true);
        b.abrir_curso("cinco-notas");
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::OuvirProfessor]);
        assert_eq!(b.mpv.comandos().len(), 1);
        assert_eq!(b.mpv.vivos(), [true]);
        b.app.rota_atual = ROTA_INICIO.to_owned();
        b.app.ao_mudar_de_rota(ROTA_CURSOS);
        assert_eq!(b.mpv.vivos(), [false], "encerrado ao sair da tela");
        assert!(!b.app.cursos.midia.audio_tocando());
        assert!(b.voz.vezes_que_parou() > 0);
    }

    #[test]
    fn fabrica_o_professor_usa_a_revisao_aprovada_e_a_chamada_cobre_so_acordes_e_intervalos() {
        let mut b = bancada(false);
        let dados = b.app.pasta_dados.clone().expect("dados");
        std::fs::write(dados.join("roteiro-fabrica-revisao.toml"), ROTEIRO_REVISADO)
            .expect("revisão");
        // Libera o exercício 8 (tríades) e abre a tela de Exercícios.
        for p in b.app.exercicios.progresso.iter_mut().take(7) {
            p.concluido = true;
        }
        assert!(b.app.exercicios.selecionar(7));
        b.app.rota_atual = ROTA_EXERCICIOS.to_owned();
        b.andar(0.1);
        let esperada = roteiro_de_fabrica()
            .expect("embutido")
            .falas
            .into_iter()
            .find(|f| f.id == "fabrica-ex08-antes")
            .expect("fala")
            .texto;
        assert_eq!(b.voz.pedidos(), [esperada], "só a aprovada na revisão");
        assert!(b.app.professor.legenda().is_some());
        // Chamada e resposta em acordes: o anúncio vem do núcleo.
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::IniciarChamadaFabrica]);
        let c = b.app.chamada.as_ref().expect("chamada");
        assert_eq!(
            c.origem,
            OrigemChamada::Fabrica {
                exercicio: "primeiros-passos/8".into()
            }
        );
        assert_eq!(
            c.anuncio.as_deref(),
            Some("Vamos tocar em chamada e resposta. Agora o acorde de Dó.")
        );
        // Com a chamada ativa, as notas do aluno não passam pelo exercício comum.
        let antes = b.app.exercicios.tentativa.registro.len();
        let t = b.app.som.agora_ns();
        b.app
            .nota_para_cursos(true, NotaMidi::nova(60).expect("nota"), t);
        assert_eq!(b.app.exercicios.tentativa.registro.len(), antes);
        // Exercício sem acorde ou intervalo: sem chamada.
        b.app.parar_chamada();
        assert!(b.app.exercicios.selecionar(1));
        b.app
            .executar_acoes_cursos(&Context::default(), vec![AcaoCursos::IniciarChamadaFabrica]);
        assert!(b.app.chamada.is_none());
        assert!(
            b.app
                .exercicios
                .mensagem
                .as_deref()
                .is_some_and(|m| m.contains("acordes e intervalos"))
        );
    }

    // --- a janela desenha ---

    fn casca_com(b: Bancada) -> (Casca<AppPianoTutor>, tempfile::TempDir, MotorDeTeste) {
        let Bancada {
            app, motor, _dados, ..
        } = b;
        (
            Casca::nova(app, config()).expect("tokens e temas"),
            _dados,
            motor,
        )
    }

    fn quadro(c: &mut Casca<AppPianoTutor>, ctx: &Context) {
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 900.0))),
            events: Vec::<Event>::new(),
            ..Default::default()
        };
        ctx.run_ui(entrada, |ui| c.desenhar(ui))
            .drop_without_applying_deltas();
    }

    #[test]
    fn a_janela_desenha_a_tela_de_cursos_em_todos_os_estados() {
        let b = bancada(true);
        let (mut c, _dados, _motor) = casca_com(b);
        let ctx = Context::default();
        // Fábrica (a primeira do seletor), sem exercício aberto.
        c.abrir(&ctx, ROTA_CURSOS.into(), Local::Centro);
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
        // Curso de tutor: árvore com Lição de assistir, exercícios e o aviso de revisão.
        c.app.cursos.selecionar(1);
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        // Exercício aberto pela rota da Árvore do Curso (a Ficha não mostra mais Exercício),
        // com áudio do professor e Chamada e resposta.
        c.abrir(&ctx, rota_do_exercicio().into(), Local::Centro);
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.app.cursos.aberto.is_some(), "a rota abriu o Exercício");
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        c.app
            .executar_acoes_cursos(&ctx, vec![AcaoCursos::IniciarChamadaCurso]);
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.app.chamada.is_some());
        // Sem professor e com mensagem de erro de instalação.
        c.app
            .executar_acoes_cursos(&ctx, vec![AcaoCursos::ProfessorFala(false)]);
        c.app.cursos.iniciar_instalacao("/nao/existe.ptcurso");
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
        // A tela de Exercícios (fábrica) também desenha, com a chamada cortada ao trocar de rota.
        c.abrir(&ctx, ROTA_EXERCICIOS.into(), Local::Centro);
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.app.chamada.is_none(), "trocar de tela corta a chamada");
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
    }

    #[test]
    fn a_janela_desenha_com_a_preferencia_de_nao_revisado_nos_dois_estados() {
        let b = bancada(true);
        let (mut c, _dados, _motor) = casca_com(b);
        let ctx = Context::default();
        c.abrir(&ctx, ROTA_CURSOS.into(), Local::Centro);
        c.app.cursos.selecionar(1);
        for usar in [true, false, true] {
            c.app
                .executar_acoes_cursos(&ctx, vec![AcaoCursos::UsarNaoRevisado(usar)]);
            for _ in 0..3 {
                quadro(&mut c, &ctx);
            }
            c.app
                .cursos
                .abrir_exercicio("s03-a14", "cinco-notas")
                .expect("aprovado abre sempre");
            c.app
                .executar_acoes_cursos(&ctx, vec![AcaoCursos::AbriuExercicio]);
            if usar {
                c.app
                    .cursos
                    .abrir_exercicio("s03-a14", "ainda-hipotese")
                    .expect("hipótese abre");
                c.app
                    .executar_acoes_cursos(&ctx, vec![AcaoCursos::AbriuExercicio]);
            }
            for _ in 0..3 {
                quadro(&mut c, &ctx);
            }
            assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
        }
    }

    #[test]
    fn curso_grande_com_18_secoes_e_150_licoes_desenha_sem_travar() {
        use crate::cursos::{CursoListado, LicaoNaArvore, SecaoNaArvore, Selo};
        use piano_tutor_curso::{EstadoConteudo, Exercicio, Mao, Modo, TipoLicao};
        let b = bancada(false);
        let (mut c, _dados, _motor) = casca_com(b);
        let ctx = Context::default();
        let exercicio = |id: String, estado| Exercicio {
            titulo: id.clone(),
            id,
            modo: Modo::Praticar,
            mao: Mao::Direita,
            estado,
            partitura: "p.musicxml".to_owned(),
            audio: None,
            alinhamento: None,
            bpm: None,
            trecho_aula: None,
        };
        let mut n = 0;
        let arvore: Vec<SecaoNaArvore> = (1..=18)
            .map(|s| SecaoNaArvore {
                id: format!("s{s:02}"),
                numero: s,
                titulo: format!("Seção {s}"),
                licoes: (0..8)
                    .map(|_| {
                        n += 1;
                        let estados = [EstadoConteudo::Aprovada, EstadoConteudo::Hipotese];
                        let exercicios: Vec<_> = estados
                            .iter()
                            .enumerate()
                            .map(|(i, e)| exercicio(format!("ex-{n}-{i}"), *e))
                            .collect();
                        LicaoNaArvore {
                            id: format!("l{n}"),
                            numero: n,
                            titulo: format!("Lição {n}"),
                            tipo: TipoLicao::Exercicio,
                            aula: None,
                            aguardando: 1,
                            exercicios,
                        }
                    })
                    .collect(),
            })
            .collect();
        c.app.cursos.cursos.push(CursoListado {
            id: "grande".to_owned(),
            titulo: "Curso grande".to_owned(),
            autor: "Autor".to_owned(),
            licenciado: None,
            licenca: None,
            versao: "1".to_owned(),
            chave_curta: None,
            selo: Selo::ChaveDesconhecida,
            pasta: None,
            manifesto: None,
            arvore,
            aprovados: 144,
            aguardando: 144,
        });
        c.abrir(&ctx, ROTA_CURSOS.into(), Local::Centro);
        let ultimo = c.app.cursos.cursos.len() - 1;
        c.app.cursos.selecionar(ultimo);
        let inicio = std::time::Instant::now();
        for usar in [true, false] {
            c.app
                .executar_acoes_cursos(&ctx, vec![AcaoCursos::UsarNaoRevisado(usar)]);
            for _ in 0..20 {
                quadro(&mut c, &ctx);
            }
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
        assert!(
            inicio.elapsed() < std::time::Duration::from_secs(20),
            "40 quadros levaram {:?}",
            inicio.elapsed()
        );
    }

    #[test]
    fn a_fonte_da_janela_tem_os_simbolos_dos_cursos() {
        let b = bancada(false);
        let (mut c, _d, _m) = casca_com(b);
        let ctx = Context::default();
        quadro(&mut c, &ctx);
        quadro(&mut c, &ctx);
        let fonte = egui::FontId::proportional(14.0);
        let usados = format!(
            "{}{}«»·…[!]{}",
            crate::chamada_app::SIMBOLO_ACERTO,
            crate::chamada_app::SIMBOLO_ERRO,
            arvore_curso::MARCA_CONCLUIDO
        );
        let faltam: String = usados
            .chars()
            .filter(|ch| !ctx.fonts_mut(|f| f.has_glyph(&fonte, *ch)))
            .collect();
        assert!(faltam.is_empty(), "símbolos ausentes: {faltam:?}");
    }

    #[test]
    fn glifos_de_marca_na_fonte_da_janela_so_a_monoespacada_tem_alguns_e_nenhuma_tem_o_visto_simples()
     {
        // Fato medido (bancada-casca 390f773): a família proporcional, a do texto e da Árvore do
        // Curso, não tem NENHUM destes; por isso a marca de concluído é o texto "[OK]". A
        // monoespaçada tem ✅ ✔ ☑ (fonte de emoji do egui), nunca ✓. Se uma troca de fonte mudar
        // isto, o teste avisa antes de uma marca virar quadradinho na tela.
        let (mut c, _d, _m) = casca_com(bancada(false));
        let ctx = Context::default();
        quadro(&mut c, &ctx);
        quadro(&mut c, &ctx);
        let tem = |familia: egui::FontFamily, ch: char| {
            ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::new(14.0, familia), ch))
        };
        for (ch, mono) in [
            ('\u{2705}', true),
            ('\u{2713}', false),
            ('\u{2714}', true),
            ('\u{2611}', true),
        ] {
            assert!(
                !tem(egui::FontFamily::Proportional, ch),
                "U+{:04X} proporcional",
                ch as u32
            );
            assert_eq!(
                tem(egui::FontFamily::Monospace, ch),
                mono,
                "U+{:04X} mono",
                ch as u32
            );
        }
    }

    #[test]
    fn navegacao_tem_o_item_cursos_antes_de_exercicios_e_a_acao_do_ribbon_abre_a_rota() {
        let app = AppPianoTutor::novo();
        let grupos = app.navegacao();
        assert!(grupos.iter().all(|g| g.rotulo != "Cursos"), "sem grupo");
        let itens = &grupos[0].itens;
        let pos = |rota: &str| itens.iter().position(|i| i.rota.como_texto() == rota);
        let (cursos, exercicios) = (
            pos(ROTA_CURSOS).expect("item Cursos"),
            pos(ROTA_EXERCICIOS).expect("item Exercícios"),
        );
        assert_eq!(cursos + 1, exercicios, "Cursos logo antes de Exercícios");
        let item = &itens[cursos];
        assert_eq!(item.rotulo, "Cursos");
        assert_eq!(
            item.topo.as_deref(),
            Some(crate::arvore_curso::ID_TOPO_SELETOR)
        );
        assert!(
            item.filhos
                .iter()
                .all(|f| f.rota.como_texto() != ROTA_CURSOS),
            "sem o filho Ficha: tocar em Cursos já abre a Ficha"
        );
        let mut c = Casca::nova(AppPianoTutor::novo(), config()).expect("casca");
        let ctx = Context::default();
        quadro(&mut c, &ctx);
        bancada_casca::executar(&ctx, crate::estado::ids::CURSOS);
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert_eq!(c.estado.historico.atual().como_texto(), ROTA_CURSOS);
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
    }

    // --- Árvore do Curso, centro e Professor fala por Aula (menu em níveis) ----------------

    const SECAO: &str = "s03";

    fn rota_da_aula(licao: &str) -> String {
        DestinoCurso::Aula {
            curso: ID_CURSO.into(),
            secao: Some(SECAO.into()),
            licao: licao.into(),
        }
        .rota()
    }

    fn rota_do_exercicio() -> String {
        DestinoCurso::Exercicio {
            curso: ID_CURSO.into(),
            secao: Some(SECAO.into()),
            licao: "s03-a14".into(),
            exercicio: "cinco-notas".into(),
        }
        .rota()
    }

    /// Abre a rota no centro e desenha alguns quadros.
    fn ir(c: &mut Casca<AppPianoTutor>, ctx: &Context, rota: &str) {
        c.abrir(ctx, rota.into(), Local::Centro);
        for _ in 0..3 {
            quadro(c, ctx);
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
    }

    fn fala_gravada(app: &AppPianoTutor) -> String {
        ler_secao(&app.banco, &secoes::professor_fala(ID_CURSO))
    }

    #[test]
    fn o_menu_comeca_em_submenus_e_o_usuario_troca_pelas_acoes_da_casca() {
        assert_eq!(config().estilo_menu, EstiloMenu::Submenus);
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        quadro(&mut c, &ctx);
        assert_eq!(c.estado.estilo_menu(), EstiloMenu::Submenus);
        // As três Ações da casca estão no Ribbon, na aba Exibir.
        let abas = AppPianoTutor::novo().abas();
        let exibir = abas.iter().find(|a| a.id == "exibir").expect("Exibir");
        let ids: Vec<&str> = exibir.acoes().collect();
        for id in [
            bancada_casca::ids::MENU_PLANO,
            bancada_casca::ids::MENU_ACORDEAO,
            bancada_casca::ids::MENU_SUBMENUS,
        ] {
            assert!(ids.contains(&id), "{id}");
        }
        bancada_casca::executar(&ctx, bancada_casca::ids::MENU_ACORDEAO);
        quadro(&mut c, &ctx);
        quadro(&mut c, &ctx);
        assert_eq!(c.estado.estilo_menu(), EstiloMenu::Acordeao);
    }

    fn cursos_do_menu(grupos: &[bancada_casca::GrupoNavegacao]) -> &bancada_casca::ItemNavegacao {
        grupos[0]
            .itens
            .iter()
            .find(|i| i.rota.como_texto() == ROTA_CURSOS)
            .expect("item Cursos")
    }

    #[test]
    fn menu_de_contexto_so_nas_aulas_de_tutor_e_marcar_grava_no_perfil() {
        use crate::aula_vista::{AulasVistas, Marca};
        let mut b = bancada(true);
        b.app.cursos.selecionar(1);
        let aula = rota_da_aula("s03-a12");
        assert!(b.app.item_tem_menu_de_contexto(&Rota::nova(aula.clone())));
        for nao in [
            ROTA_CURSOS.to_owned(),
            "cursos:teste.sintetico:s03".to_owned(),
            rota_do_exercicio(),
            "cursos:fabrica:primeiros-passos".to_owned(),
            ROTA_EXERCICIOS.to_owned(),
        ] {
            assert!(
                !b.app.item_tem_menu_de_contexto(&Rota::nova(nao.clone())),
                "{nao}"
            );
        }
        b.app.marcar_aula(ID_CURSO, "s03-a12", Marca::Marcada);
        let salvo =
            AulasVistas::de_texto(&ler_secao(&b.app.banco, &secoes::aulas_vistas(ID_CURSO)));
        assert_eq!(salvo.marca("s03-a12"), Some(Marca::Marcada));
        let g = b.app.navegacao();
        assert!(
            cursos_do_menu(&g).filhos[0].filhos[0]
                .rotulo
                .starts_with("✅ Aula 12")
        );
        b.app.marcar_aula(ID_CURSO, "s03-a12", Marca::Desmarcada);
        let g = b.app.navegacao();
        assert!(
            !cursos_do_menu(&g).filhos[0].filhos[0]
                .rotulo
                .starts_with("✅")
        );
    }

    #[test]
    fn o_item_cursos_tem_a_arvore_do_curso_escolhido_no_segundo_nivel() {
        let mut b = bancada(true);
        b.app.cursos.selecionar(1);
        let grupos = b.app.navegacao();
        let rotulos: Vec<&str> = grupos.iter().map(|g| g.rotulo.as_str()).collect();
        assert_eq!(rotulos, ["Piano Tutor", "Tutor"]);
        let g = cursos_do_menu(&grupos);
        assert_eq!(g.rota.como_texto(), ROTA_CURSOS, "a Ficha");
        let secao = &g.filhos[0];
        assert_eq!(secao.rotulo, "Seção 3: Mão direita");
        let aula = &secao.filhos[1];
        assert_eq!(aula.rotulo, "Aula 14: Cinco notas");
        assert_eq!(
            aula.contagem,
            Some(4),
            "aprovados e não revisados que faltam"
        );
        assert!(aula.filhos.iter().all(|x| x.contagem.is_none()));
        // Sem "Usar conteúdo não revisado", só os aprovados contam e aparecem.
        b.app.cursos.usar_nao_revisado = false;
        let grupos = b.app.navegacao();
        let g = cursos_do_menu(&grupos);
        assert_eq!(g.filhos[0].filhos[1].contagem, Some(2));
        assert_eq!(g.filhos[0].filhos[1].filhos.len(), 2);
        assert!(bancada_casca::navegacao::validar(&b.app.navegacao()).is_empty());
        // No Curso de fábrica, Lição › Exercício.
        b.app.cursos.selecionar(0);
        let grupos = b.app.navegacao();
        let g = cursos_do_menu(&grupos);
        assert_eq!(g.filhos.len(), b.app.exercicios.licoes.len());
        assert!(g.filhos[0].rota.como_texto().starts_with("cursos:fabrica:"));
        assert!(!g.filhos[0].filhos.is_empty());
    }

    #[test]
    fn a_rota_do_exercicio_abre_o_exercicio_e_a_trilha_e_curso_secao_aula_exercicio() {
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_do_exercicio());
        assert_eq!(c.app.rota_atual, ROTA_CURSOS);
        assert_eq!(c.app.cursos.curso_selecionado().id, ID_CURSO);
        let a = c.app.cursos.aberto.as_ref().expect("Exercício aberto");
        assert_eq!(a.exercicio.id, "cinco-notas");
        let trilha: Vec<String> = c
            .app
            .trilha(&Rota::nova(rota_do_exercicio()))
            .iter()
            .map(|e| format!("{e:?}"))
            .collect();
        let texto = trilha.join(" > ");
        for parte in [
            "Início",
            "Curso Sintético de Teste",
            "Seção 3: Mão direita",
            "Aula 14: Cinco notas",
            "Cinco notas no piano",
        ] {
            assert!(texto.contains(parte), "{parte} em {texto}");
        }
        // Da Ficha ao Exercício e de volta: a Ficha fecha o que estava aberto.
        ir(&mut c, &ctx, ROTA_CURSOS);
        assert!(c.app.cursos.aberto.is_none() && c.app.cursos.player.is_none());
    }

    #[test]
    fn aula_so_com_video_nao_abre_exercicio_e_sem_o_arquivo_avisa_em_vez_de_quebrar() {
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_da_aula("s03-a12"));
        assert!(c.app.cursos.aberto.is_none());
        assert!(c.app.cursos.player.is_none(), "sem a pasta dos vídeos");
        assert!(
            c.app.cursos.aviso_video.is_some(),
            "o aviso diz o que fazer com o vídeo"
        );
    }

    #[test]
    fn aula_com_video_e_exercicio_sem_o_arquivo_cai_na_partitura_e_teclado() {
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        assert!(c.app.cursos.player.is_none());
        let a = c.app.cursos.aberto.as_ref().expect("primeiro Exercício");
        assert_eq!(a.exercicio.id, "cinco-notas");
        assert!(c.app.cursos.aviso_video.is_some());
    }

    #[test]
    fn professor_fala_comeca_desligado_com_video_do_tutor_e_a_escolha_fica_por_aula() {
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_do_exercicio());
        assert!(!c.app.professor.ligado(), "a Aula tem o vídeo do tutor");
        assert_eq!(fala_gravada(&c.app), "", "nada escolhido, nada gravado");
        // O aluno liga: vale já e fica no perfil, só para esta Aula.
        c.app.definir_professor_da_aula(true);
        assert!(c.app.professor.ligado());
        assert_eq!(fala_gravada(&c.app), "s03-a14=1\n");
        // Outra Aula com vídeo volta ao valor inicial; esta guarda a escolha.
        ir(&mut c, &ctx, &rota_da_aula("s03-a12"));
        assert!(!c.app.professor.ligado());
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        assert!(c.app.professor.ligado());
        // Desligar de novo também é escolha salva.
        c.app.definir_professor_da_aula(false);
        assert_eq!(fala_gravada(&c.app), "s03-a14=0\n");
        // Trocar de perfil lê o que o outro perfil guarda para a Aula aberta.
        let meu = c.app.banco.ativo().expect("ativo");
        assert!(!meu.de_fabrica, "gravar saiu do perfil de fábrica");
        let outro = c.app.banco.criar("Outro", meu.id).expect("criar");
        c.app.banco.ativar(outro.id).expect("ativar");
        c.app.carregar_retratos();
        c.app.sincronizar_professor_da_aula();
        assert!(!c.app.professor.ligado());
        c.app.definir_professor_da_aula(true);
        c.app.banco.ativar(meu.id).expect("ativar");
        c.app.carregar_retratos();
        c.app.sincronizar_professor_da_aula();
        assert!(
            !c.app.professor.ligado(),
            "o perfil de origem manteve o seu"
        );
    }

    #[test]
    fn aula_sem_video_do_tutor_comeca_ligada_e_o_professor_diz_o_antes() {
        let b = bancada(true);
        let voz = b.voz.clone();
        let (mut c, _d, _m) = casca_com(b);
        let ctx = Context::default();
        // A Aula passa a não ter o vídeo do tutor: parte do Curso sintético, sem `aula`.
        c.app.cursos.cursos[1].arvore[0].licoes[1].aula = None;
        c.app.professor.aplicar_ligado(false);
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        assert!(c.app.professor.ligado(), "sem vídeo do tutor, ligado");
        assert_eq!(
            c.app
                .cursos
                .aberto
                .as_ref()
                .map(|a| a.exercicio.id.as_str()),
            Some("cinco-notas"),
            "Exercício sem vídeo: partitura e teclado, no primeiro"
        );
        assert!(c.app.cursos.player.is_none() && c.app.cursos.aviso_video.is_none());
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(
            voz.pedidos()
                .contains(&"Vamos tocar as cinco notas.".to_owned()),
            "{:?}",
            voz.pedidos()
        );
    }

    #[test]
    fn fabrica_professor_fala_por_licao_e_comeca_ligado() {
        use crate::arvore_curso::DestinoCurso as D;
        let (mut c, _d, _m) = casca_com(bancada(false));
        let ctx = Context::default();
        let livres: Vec<usize> = (0..c.app.exercicios.licoes.len())
            .filter(|l| {
                let f = &c.app.exercicios.faixas[*l];
                !f.is_empty() && c.app.exercicios.desbloqueado(f.start)
            })
            .collect();
        assert!(livres.len() >= 2, "há Lições liberadas de início");
        let rota = |l: usize| {
            let x = &c.app.exercicios.exercicios[c.app.exercicios.faixas[l].start];
            D::Exercicio {
                curso: crate::cursos::ID_FABRICA.into(),
                secao: None,
                licao: c.app.exercicios.licoes[l].id.clone(),
                exercicio: x.id.clone(),
            }
            .rota()
        };
        let (r0, r1) = (rota(livres[0]), rota(livres[1]));
        let (l0, l1) = (
            c.app.exercicios.licoes[livres[0]].id.clone(),
            c.app.exercicios.licoes[livres[1]].id.clone(),
        );
        ir(&mut c, &ctx, &r0);
        assert_eq!(
            c.app.rota_atual, ROTA_EXERCICIOS,
            "a tela guiada de Exercícios"
        );
        assert_eq!(
            c.app.exercicios.exercicio().map(|x| x.licao),
            Some(livres[0])
        );
        assert!(c.app.professor.ligado(), "sem vídeo de tutor, ligado");
        c.app.definir_professor_da_aula(false);
        let secao = secoes::professor_fala(crate::cursos::ID_FABRICA);
        assert_eq!(ler_secao(&c.app.banco, &secao), format!("{l0}=0\n"));
        ir(&mut c, &ctx, &r1);
        assert!(c.app.professor.ligado(), "outra Lição, outro valor");
        ir(&mut c, &ctx, &r0);
        assert!(!c.app.professor.ligado(), "a Lição guardou a escolha");
        assert!(ler_secao(&c.app.banco, &secao).contains(&format!("{l0}=0")));
        assert!(!ler_secao(&c.app.banco, &secao).contains(&l1));
    }

    #[test]
    fn controles_da_aula_so_aparecem_com_aula_aberta_e_o_seletor_troca_e_grava_o_curso() {
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        assert!(c.app.aula_aberta().is_none());
        ir(&mut c, &ctx, &rota_do_exercicio());
        let aula = c.app.aula_aberta().expect("Aula aberta");
        assert_eq!(
            (aula.curso.as_str(), aula.licao.as_str()),
            (ID_CURSO, "s03-a14")
        );
        assert!(aula.tem_video_do_tutor);
        // As duas funções provisórias desenham sem janela e sem quebrar.
        let entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            ..Default::default()
        };
        ctx.run_ui(entrada, |ui| {
            c.app.desenhar_controles_da_aula(ui);
            c.app.desenhar_seletor_de_curso(ui);
        })
        .drop_without_applying_deltas();
        // Trocar o Curso ativo grava no perfil e volta à Ficha.
        c.app.cursos.selecionar(0);
        c.app.gravar_retratos();
        c.app.cursos.selecionar_por_id(ID_CURSO);
        c.app.gravar_retratos();
        let gravado = ler_secao(&c.app.banco, crate::retratos::secoes::CURSOS);
        assert!(gravado.contains(ID_CURSO), "{gravado}");
    }

    #[test]
    fn rota_de_aula_e_exercicio_e_lembrada_como_secao_e_rota_que_sumiu_volta_ao_inicio() {
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_do_exercicio());
        let lembrada = c.app.rota_para_lembrar().expect("lembra");
        assert_eq!(
            lembrada,
            DestinoCurso::Secao {
                curso: ID_CURSO.into(),
                secao: SECAO.into()
            }
            .rota()
        );
        assert_eq!(
            c.app.retrato(crate::retratos::secoes::APP),
            format!("rota={lembrada}\n")
        );
        c.app
            .gravar_secao(crate::retratos::secoes::APP, &format!("rota={lembrada}\n"));
        assert_eq!(c.app.rota_inicial().como_texto(), lembrada);
        c.app.gravar_secao(
            crate::retratos::secoes::APP,
            "rota=cursos:outro.curso:s01\n",
        );
        assert_eq!(c.app.rota_inicial().como_texto(), ROTA_INICIO);
    }

    #[test]
    fn o_player_desenha_em_cada_tela_da_aula_e_a_rota_do_exercicio_reposiciona_o_player_aberto() {
        use crate::tela_player_aula::EstadoPlayer;
        let (mut c, _d, _m) = casca_com(bancada(true));
        let ctx = Context::default();
        let abrir_player_falso = |c: &mut Casca<AppPianoTutor>, licao: &str| {
            let trechos = c.app.cursos.trechos_da_licao(licao);
            let arquivo = std::path::PathBuf::from(format!("{licao}.mp4"));
            c.app.cursos.player = Some(EstadoPlayer::abrir(licao, arquivo, 0.0, trechos));
        };
        // Aula só com vídeo: a tela de vídeo (sem partitura nem teclado).
        ir(&mut c, &ctx, &rota_da_aula("s03-a12"));
        abrir_player_falso(&mut c, "s03-a12");
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
        assert!(c.app.cursos.player.is_some());
        // Aula com vídeo e Exercício: o Player de Aula.
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        abrir_player_falso(&mut c, "s03-a14");
        for _ in 0..3 {
            quadro(&mut c, &ctx);
        }
        assert!(c.estado.erros.is_empty(), "{:?}", c.estado.erros);
        // O Exercício da mesma Aula não recria o Player: leva-o ao trecho e abre o Exercício.
        ir(&mut c, &ctx, &rota_do_exercicio());
        assert!(c.app.cursos.player.is_some(), "o mesmo Player segue aberto");
        assert_eq!(
            c.app
                .cursos
                .aberto
                .as_ref()
                .map(|a| a.exercicio.id.as_str()),
            Some("cinco-notas")
        );
        // Sair da Aula fecha o Player.
        ir(&mut c, &ctx, ROTA_CURSOS);
        assert!(c.app.cursos.player.is_none() && c.app.cursos.aberto.is_none());
    }

    /// Pasta de vídeos com o arquivo da Aula 14 (e nenhum da Aula 12).
    fn pasta_com_a_aula_14(c: &mut Casca<AppPianoTutor>) -> tempfile::TempDir {
        let videos = tempfile::tempdir().expect("videos");
        std::fs::write(videos.path().join("14 - Cinco notas.mp4"), b"video").expect("grava");
        c.app
            .cursos
            .definir_pasta_de_videos(&videos.path().display().to_string());
        videos
    }

    fn vivos(ex: &ExecutorFalso) -> usize {
        ex.vivos().into_iter().filter(|v| *v).count()
    }

    #[test]
    fn trocar_de_aula_ou_sair_dela_para_o_video_da_anterior_e_nunca_ha_dois_vivos() {
        let b = bancada(true);
        let ex = b.mpv.clone();
        let (mut c, _d, _m) = casca_com(b);
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_da_aula("s03-a12")); // escolhe o Curso; ainda sem a pasta
        let _videos = pasta_com_a_aula_14(&mut c);

        // Aula 14: o vídeo abre (aqui no mpv externo; o embutido não existe nos testes).
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        assert_eq!(
            vivos(&ex),
            1,
            "o vídeo da Aula 14 toca: {:?}",
            c.app.cursos.aviso_video
        );
        // O Exercício da mesma Aula só reposiciona: não abre outro vídeo.
        ir(&mut c, &ctx, &rota_do_exercicio());
        assert_eq!(ex.comandos().len(), 1, "reposicionar não reabre o vídeo");
        assert_eq!(vivos(&ex), 1);

        // Aula 12: o arquivo não existe. O aviso aparece e o vídeo da 14 PARA.
        ir(&mut c, &ctx, &rota_da_aula("s03-a12"));
        let aviso = c.app.cursos.aviso_video.clone().expect("aviso");
        assert!(aviso.erro && aviso.texto.contains("12 - Para assistir.mp4"));
        assert_eq!(vivos(&ex), 0, "sem o arquivo, nada fica tocando");

        // De volta à 14 e dela para a Ficha do Curso: sair da Aula para o vídeo.
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        assert_eq!(vivos(&ex), 1);
        ir(&mut c, &ctx, ROTA_CURSOS);
        assert_eq!(vivos(&ex), 0, "a Ficha não tem vídeo");

        // E trocar pela árvore de uma Aula com vídeo para outra: no máximo um vivo.
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        std::fs::write(
            std::path::Path::new(&c.app.cursos.pasta_de_videos().expect("pasta"))
                .join("12 - Para assistir.mp4"),
            b"video",
        )
        .expect("grava");
        ir(&mut c, &ctx, &rota_da_aula("s03-a12"));
        assert_eq!(vivos(&ex), 1, "só o da Aula 12");
    }

    #[test]
    fn abrir_o_player_de_uma_aula_sem_arquivo_encerra_o_que_tocava_e_o_video_nao_morre_sozinho() {
        use crate::tela_player_aula::{EstadoPlayer, abrir_player};
        let b = bancada(true);
        let ex = b.mpv.clone();
        let (mut c, _d, _m) = casca_com(b);
        let ctx = Context::default();
        ir(&mut c, &ctx, &rota_da_aula("s03-a12"));
        let _videos = pasta_com_a_aula_14(&mut c);
        // Um Player aberto e o mpv externo da Aula 14 vivos (como depois de "Ver vídeo").
        let trechos = c.app.cursos.trechos_da_licao("s03-a14");
        c.app.cursos.player = Some(EstadoPlayer::abrir(
            "s03-a14",
            std::path::PathBuf::from("14 - Cinco notas.mp4"),
            0.0,
            trechos,
        ));
        c.app.cursos.ver_video("s03-a14", None);
        assert_eq!(vivos(&ex), 1);
        // O Player pedido é de uma Aula cujo arquivo não existe: "Não achei o vídeo".
        abrir_player(&mut c.app.cursos, "s03-a12", None);
        let aviso = c.app.cursos.aviso_video.clone().expect("aviso");
        assert!(
            aviso.erro && aviso.texto.contains("Não achei o vídeo"),
            "{aviso:?}"
        );
        assert!(
            c.app.cursos.player.is_none(),
            "o Player da outra Aula acabou"
        );
        assert_eq!(vivos(&ex), 0, "nenhum vídeo segue tocando");

        // O Player abre o Exercício do trecho em que está: isso não derruba o vídeo dele.
        ir(&mut c, &ctx, &rota_da_aula("s03-a14"));
        assert_eq!(vivos(&ex), 1, "{:?}", c.app.cursos.aviso_video);
        for _ in 0..5 {
            quadro(&mut c, &ctx);
        }
        assert!(c.app.cursos.aberto.is_some() || c.app.cursos.player.is_some());
        assert_eq!(vivos(&ex), 1);
        assert_eq!(
            ex.comandos().len(),
            2,
            "um por abertura, nenhuma reabertura"
        );
    }

    #[test]
    fn as_escolhas_de_tela_voltam_na_proxima_execucao_na_mesma_pasta_de_dados() {
        use crate::preferencias::PreferenciasPartitura;
        use crate::tela_player_aula::OpcoesPlayer;
        let mut b = bancada(true);
        // Zoom do espelho (Teclado), Curso escolhido, velocidade e tamanho do Player, partitura.
        b.app.espelho.definir_zoom(1.5);
        b.app.cursos.selecionar(1);
        let curso = b.app.cursos.curso_selecionado().id.clone();
        b.app.cursos.opcoes_player = OpcoesPlayer {
            velocidade: 0.75,
            fracao_video: 0.6,
            altura_topo: 240.0,
            video_a_direita: true,
            ..OpcoesPlayer::default()
        };
        let partitura = PreferenciasPartitura {
            zoom: 1.5,
            ..PreferenciasPartitura::default()
        };
        b.app
            .gravar_secao(secoes::PARTITURA, &partitura.para_texto());
        b.app.gravar_retratos();

        let dados = b.app.pasta_dados.clone().expect("dados");
        let novo = AppPianoTutor::com_dispositivos(Dispositivos {
            fonte_midi: Box::new(FonteFalsa::nova(Vec::<String>::new())),
            relogio: Arc::new(RelogioManual::novo()),
            som: servico_pronto(Arc::new(RelogioManual::novo())).0,
            pasta_sessoes: Some(dados.join("sessoes")),
            baixador_sf2: None,
        });
        assert!((novo.espelho.zoom() - 1.5).abs() < 1e-6, "zoom do espelho");
        assert_eq!(novo.cursos.curso_selecionado().id, curso, "Curso escolhido");
        let o = novo.cursos.opcoes_player;
        assert!((o.velocidade - 0.75).abs() < 1e-9, "velocidade do Player");
        assert!((o.fracao_video - 0.6).abs() < 1e-6, "tamanho do vídeo");
        assert!((o.altura_topo - 240.0).abs() < 1e-3, "altura do topo");
        assert!(o.video_a_direita, "vídeo à direita");
        assert!(
            (novo.partitura.zoom - 1.5).abs() < 1e-6,
            "zoom da partitura"
        );
    }
}
