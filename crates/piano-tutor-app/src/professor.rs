//! O professor que fala durante um Exercício (M4, etapa 6): escolhe a fala certa do Roteiro para
//! cada momento (`antes`, `passo`, `acerto`, `erro`, `depois`), diz pela [`Voz`] e guarda o texto
//! dito para a tela mostrar (acessibilidade: quem não ouve, lê).
//!
//! - só falas **aprovadas** são ditas ([`falas_para_dizer`]), a menos que a preferência "Usar
//!   conteúdo não revisado" esteja ligada (padrão): então `hipotese` e `em_revisao` também são
//!   ditas, com a legenda marcada "não revisado" e **as aprovadas com prioridade** quando há
//!   várias para o mesmo momento ([`falas_para_dizer_com`]); rejeitada nunca vira voz;
//! - havendo várias falas para o mesmo momento, sorteia uma que **não seja a mesma** dita da
//!   última vez ([`escolher_sem_repetir`]);
//! - o interruptor "Professor fala" e "Usar conteúdo não revisado" são preferências gravadas
//!   (`preferencias-professor.txt`, chaves `fala` e `nao_revisado`); desligado, o professor não diz nem mostra nada do Roteiro;
//! - sem voz instalada ([`VozMuda`](crate::professor_falante::VozMuda)) o texto aparece do mesmo
//!   jeito, cada fala por um tempo proporcional ao tamanho, e [`Professor::aviso_de_voz`] traz
//!   o COMO_INSTALAR_A_VOZ.
//!
//! O professor não toca nada nem sabe de partitura: quem observa o Exercício chama
//! [`Professor::dizer`] com o momento.

use crate::professor_falante::{
    ErroVoz, EstadoConteudo, EstadoVoz, LICAO_DE_FABRICA, Momento, Roteiro, Voz,
    falas_para_dizer_com, id_de_exercicio_de_fabrica, roteiro_de_fabrica,
};
use piano_tutor_core::chamada_resposta::estimar_duracao_da_fala_s;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Preferências do professor, na pasta de dados (arquivo próprio, como as da partitura).
pub const ARQUIVO_PREFERENCIAS_PROFESSOR: &str = "preferencias-professor.txt";

/// Escolhe uma fala entre `candidatas`, evitando repetir `ultima` quando há outra opção.
/// `sorteio` é qualquer número (o chamador sorteia); vazio devolve `None`.
pub fn escolher_sem_repetir<'a>(
    candidatas: &[&'a str],
    ultima: Option<&str>,
    sorteio: u64,
) -> Option<&'a str> {
    let diferentes: Vec<&'a str> = candidatas
        .iter()
        .copied()
        .filter(|c| Some(*c) != ultima)
        .collect();
    let pool = if diferentes.is_empty() {
        candidatas
    } else {
        &diferentes
    };
    if pool.is_empty() {
        return None;
    }
    pool.get((sorteio % pool.len() as u64) as usize).copied()
}

#[derive(Clone, Debug)]
struct Contexto {
    licao: String,
    exercicio: String,
    roteiro: Option<Roteiro>,
}

/// O professor falante do app. Veja o módulo.
pub struct Professor {
    voz: Box<dyn Voz>,
    ligado: bool,
    /// Preferência "Usar conteúdo não revisado" (padrão: ligada).
    usar_nao_revisado: bool,
    arquivo: Option<PathBuf>,
    contexto: Option<Contexto>,
    /// Falas esperando a vez, com a marca "não revisada".
    fila: VecDeque<(String, bool)>,
    legenda: Option<String>,
    /// A legenda atual vem de uma fala não revisada (a tela põe o selo).
    legenda_nao_revisada: bool,
    ultimas: Vec<(Momento, Option<usize>, String)>,
    semente: u64,
    agora_s: f64,
    /// Voz muda: instante até o qual a fala atual fica na tela antes da próxima.
    livre_em_s: f64,
    erro_de_voz: Option<ErroVoz>,
}

impl std::fmt::Debug for Professor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Professor")
            .field("ligado", &self.ligado)
            .field("legenda", &self.legenda)
            .finish_non_exhaustive()
    }
}

impl Professor {
    /// Lê a preferência de `pasta_dados` (padrão: fala ligada).
    pub fn novo(voz: Box<dyn Voz>, pasta_dados: Option<&Path>) -> Self {
        let arquivo = pasta_dados.map(|p| p.join(ARQUIVO_PREFERENCIAS_PROFESSOR));
        let (ligado, usar_nao_revisado) = arquivo
            .as_deref()
            .and_then(|a| std::fs::read_to_string(a).ok())
            .map_or((true, true), |t| ler_preferencias(&t));
        let semente = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
            | 1;
        Self {
            voz,
            ligado,
            usar_nao_revisado,
            arquivo,
            contexto: None,
            fila: VecDeque::new(),
            legenda: None,
            legenda_nao_revisada: false,
            ultimas: Vec::new(),
            semente,
            agora_s: 0.0,
            livre_em_s: 0.0,
            erro_de_voz: None,
        }
    }

    /// Professor sem voz e sem preferência gravada (testes e telas sem pasta de dados).
    pub fn mudo() -> Self {
        Self::novo(Box::new(crate::professor_falante::VozMuda::nova()), None)
    }

    pub fn ligado(&self) -> bool {
        self.ligado
    }

    /// Liga ou desliga o professor e grava a preferência. Desligado, corta a fala em curso.
    pub fn definir_ligado(&mut self, ligado: bool) {
        if self.ligado == ligado {
            return;
        }
        self.ligado = ligado;
        if !ligado {
            self.parar();
            self.legenda = None;
        }
        self.gravar_preferencias();
    }

    /// Aplica o "Professor fala" da Aula aberta **sem gravar** no arquivo do professor: quem
    /// guarda a escolha é o perfil, por Aula ([`crate::professor_por_aula`]). Desligado, corta a
    /// fala em curso.
    pub fn aplicar_ligado(&mut self, ligado: bool) {
        if self.ligado == ligado {
            return;
        }
        self.ligado = ligado;
        if !ligado {
            self.parar();
            self.legenda = None;
        }
    }

    /// "Usar conteúdo não revisado": o professor também diz as falas `hipotese` e `em_revisao`
    /// (nunca as `rejeitada`). Padrão: ligado.
    pub fn usar_nao_revisado(&self) -> bool {
        self.usar_nao_revisado
    }

    /// Liga ou desliga a preferência e grava junto das do professor.
    pub fn definir_usar_nao_revisado(&mut self, usar: bool) {
        if self.usar_nao_revisado == usar {
            return;
        }
        self.usar_nao_revisado = usar;
        self.gravar_preferencias();
    }

    fn gravar_preferencias(&self) {
        let Some(a) = &self.arquivo else {
            return;
        };
        if let Some(p) = a.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(
            a,
            format!(
                "# Piano Tutor: preferências do professor v1\nfala={}\nnao_revisado={}\n",
                u8::from(self.ligado),
                u8::from(self.usar_nao_revisado)
            ),
        );
    }

    /// Fixa o sorteio (testes).
    pub fn definir_semente(&mut self, semente: u64) {
        self.semente = semente | 1;
    }

    fn sortear(&mut self) -> u64 {
        // xorshift64*: suficiente para variar a fala, sem dependência.
        let mut x = self.semente;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.semente = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11
    }

    // --- contexto ---

    /// Abre um Exercício: guarda de onde vêm as falas, corta o que estava dizendo e diz o `antes`.
    pub fn abrir(&mut self, licao: &str, exercicio: &str, roteiro: Option<Roteiro>) {
        self.parar();
        self.legenda = None;
        self.ultimas.clear();
        self.contexto = Some(Contexto {
            licao: licao.to_owned(),
            exercicio: exercicio.to_owned(),
            roteiro,
        });
        self.dizer(Momento::Antes, None, false);
    }

    /// Abre o exercício de fábrica `id` (o id da Lição em TOML). `roteiro` é o da fábrica com a revisão
    /// aplicada (`revisao::roteiro_de_fabrica_revisado`); sem ele, o embutido no app.
    pub fn abrir_fabrica(&mut self, id: &str, roteiro: Option<Roteiro>) {
        self.abrir(
            LICAO_DE_FABRICA,
            &id_de_exercicio_de_fabrica(id),
            roteiro.or_else(|| roteiro_de_fabrica().ok()),
        );
    }

    /// Troca a voz (o app detecta o Piper depois de criar o professor).
    pub fn trocar_voz(&mut self, voz: Box<dyn Voz>) {
        self.parar();
        self.voz = voz;
        self.erro_de_voz = None;
    }

    /// Larga o Exercício atual (ao sair da tela).
    pub fn fechar(&mut self) {
        self.parar();
        self.contexto = None;
        self.legenda = None;
    }

    /// Há alguma fala aprovada neste Exercício (em qualquer momento)?
    pub fn tem_falas_aprovadas(&self) -> bool {
        self.tem_falas(false)
    }

    /// Há alguma fala que o professor pode dizer neste Exercício, conforme a preferência
    /// "Usar conteúdo não revisado" (aprovadas, e as não revisadas se estiver ligada)?
    pub fn tem_falas_para_dizer(&self) -> bool {
        self.tem_falas(self.usar_nao_revisado)
    }

    fn tem_falas(&self, permitir_nao_revisado: bool) -> bool {
        let Some(c) = &self.contexto else {
            return false;
        };
        c.roteiro.as_ref().is_some_and(|r| {
            r.falas_utilizaveis(permitir_nao_revisado).any(|f| {
                f.licao == c.licao && f.exercicio.as_deref().is_none_or(|e| e == c.exercicio)
            })
        })
    }

    // --- falar ---

    /// Pede a fala do `momento` (e do `passo`, se for o caso). Devolve `true` se havia fala
    /// aprovada e ela entrou na fila. Com `so_se_livre`, não enfileira enquanto o professor
    /// ainda fala (para comentários de erro não se acumularem).
    pub fn dizer(&mut self, momento: Momento, passo: Option<usize>, so_se_livre: bool) -> bool {
        if !self.ligado || (so_se_livre && !self.livre()) {
            return false;
        }
        let permitir = self.usar_nao_revisado;
        let candidatas: Vec<(String, bool)> = {
            let Some(c) = &self.contexto else {
                return false;
            };
            let Some(roteiro) = &c.roteiro else {
                return false;
            };
            falas_para_dizer_com(
                roteiro,
                &c.licao,
                Some(&c.exercicio),
                momento,
                passo,
                permitir,
            )
            .iter()
            .map(|f| {
                (
                    f.texto.trim().to_owned(),
                    f.estado != EstadoConteudo::Aprovada,
                )
            })
            .filter(|(t, _)| !t.is_empty())
            .collect()
        };
        if candidatas.is_empty() {
            return false;
        }
        let ultima = self
            .ultimas
            .iter()
            .find(|(m, p, _)| *m == momento && *p == passo)
            .map(|(_, _, t)| t.clone());
        let sorteio = self.sortear();
        let refs: Vec<&str> = candidatas.iter().map(|(t, _)| t.as_str()).collect();
        let Some(texto) =
            escolher_sem_repetir(&refs, ultima.as_deref(), sorteio).map(str::to_owned)
        else {
            return false;
        };
        let nao_revisada = candidatas.iter().any(|(t, nr)| *nr && *t == texto)
            && !candidatas.iter().any(|(t, nr)| !*nr && *t == texto);
        match self
            .ultimas
            .iter_mut()
            .find(|(m, p, _)| *m == momento && *p == passo)
        {
            Some(e) => e.2.clone_from(&texto),
            None => self.ultimas.push((momento, passo, texto.clone())),
        }
        self.fila.push_back((texto, nao_revisada));
        true
    }

    /// Diz `texto` já (um anúncio do modo Chamada e resposta), cortando a fala anterior e a
    /// fila. Devolve `true` se uma **voz** vai dizê-lo (aí o fim da fala é avisado por
    /// [`Professor::falando`]); `false` se o texto só aparece na tela.
    pub fn anunciar(&mut self, texto: &str) -> bool {
        self.fila.clear();
        if !self.ligado {
            return false;
        }
        let com_voz = self.voz_pronta();
        self.dizer_agora(texto, false);
        com_voz && self.voz.falando()
    }

    fn dizer_agora(&mut self, texto: &str, nao_revisada: bool) {
        let texto = texto.trim();
        if texto.is_empty() {
            return;
        }
        self.legenda = Some(texto.to_owned());
        self.legenda_nao_revisada = nao_revisada;
        self.livre_em_s = if self.voz_pronta() {
            0.0
        } else {
            self.agora_s + estimar_duracao_da_fala_s(texto)
        };
        if let Err(e) = self.voz.falar(texto) {
            self.erro_de_voz = Some(e);
        }
    }

    /// Um passo por quadro: guarda o instante, recolhe erro de voz e diz a próxima da fila
    /// quando o professor terminou a anterior.
    pub fn atualizar(&mut self, agora_s: f64) {
        if agora_s.is_finite() {
            self.agora_s = agora_s;
        }
        if let Some(e) = self.voz.tomar_erro() {
            self.erro_de_voz = Some(e);
        }
        if !self.ligado {
            self.fila.clear();
            return;
        }
        if self.ocioso()
            && let Some((texto, nao_revisada)) = self.fila.pop_front()
        {
            self.dizer_agora(&texto, nao_revisada);
        }
    }

    fn voz_pronta(&self) -> bool {
        self.voz.estado() == EstadoVoz::Pronta
    }

    /// A voz (ou o tempo da legenda, se for muda) terminou a fala anterior.
    fn ocioso(&self) -> bool {
        !self.voz.falando() && self.agora_s >= self.livre_em_s
    }

    /// Ocioso e sem nada na fila.
    fn livre(&self) -> bool {
        self.fila.is_empty() && self.ocioso()
    }

    /// A voz ainda está dizendo algo (síntese ou reprodução).
    pub fn falando(&self) -> bool {
        self.voz.falando()
    }

    /// Corta a fala em curso e esvazia a fila.
    pub fn parar(&mut self) {
        self.fila.clear();
        self.voz.parar();
        self.livre_em_s = 0.0;
    }

    // --- tela ---

    /// Última fala dita, para mostrar na tela.
    pub fn legenda(&self) -> Option<&str> {
        self.legenda.as_deref()
    }

    /// A última fala dita ainda não foi revisada pelo tutor (a tela mostra o selo).
    pub fn legenda_nao_revisada(&self) -> bool {
        self.legenda.is_some() && self.legenda_nao_revisada
    }

    /// Aviso para o aluno quando não há voz (ou a voz falhou): COMO_INSTALAR_A_VOZ. Só com o
    /// professor ligado.
    pub fn aviso_de_voz(&self) -> Option<String> {
        if !self.ligado {
            return None;
        }
        if let EstadoVoz::Indisponivel(m) = self.voz.estado() {
            return Some(m);
        }
        self.erro_de_voz.as_ref().map(ToString::to_string)
    }

    /// Há voz de verdade (não a muda) e o professor está ligado.
    pub fn com_voz(&self) -> bool {
        self.ligado && self.voz_pronta()
    }
}

/// `(fala, nao_revisado)` do arquivo de preferências; chave ausente ou ilegível vale ligado.
fn ler_preferencias(texto: &str) -> (bool, bool) {
    let ligada = |chave: &str| {
        texto
            .lines()
            .filter_map(|l| l.trim().split_once('='))
            .find(|(k, _)| k.trim() == chave)
            .is_none_or(|(_, v)| !matches!(v.trim(), "0" | "false"))
    };
    (ligada("fala"), ligada("nao_revisado"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::professor_falante::{VozFalsa, VozMuda, ler_roteiro};

    const ROTEIRO: &str = r#"
formato_versao = 1

[[falas]]
id = "a1"
licao = "l1"
exercicio = "ex"
momento = "antes"
texto = "Vamos começar."
estado = "aprovada"

[[falas]]
id = "a2"
licao = "l1"
exercicio = "ex"
momento = "antes"
texto = "Esta é hipótese."
estado = "hipotese"

[[falas]]
id = "c1"
licao = "l1"
momento = "acerto"
texto = "Muito bem."
estado = "aprovada"

[[falas]]
id = "c2"
licao = "l1"
momento = "acerto"
texto = "Isso mesmo."
estado = "aprovada"

[[falas]]
id = "c3"
licao = "l1"
momento = "acerto"
texto = "Perfeito."
estado = "aprovada"

[[falas]]
id = "p1"
licao = "l1"
exercicio = "ex"
momento = "passo"
passo = 2
texto = "Agora o Mi."
estado = "aprovada"
"#;

    fn professor_falso() -> (Professor, VozFalsa) {
        let voz = VozFalsa::nova();
        let mut p = Professor::novo(Box::new(voz.clone()), None);
        p.definir_semente(7);
        (p, voz)
    }

    fn abrir_teste(p: &mut Professor) {
        p.abrir("l1", "ex", Some(ler_roteiro(ROTEIRO).expect("roteiro")));
    }

    #[test]
    fn escolhe_sem_repetir_a_ultima_quando_ha_outra() {
        assert_eq!(escolher_sem_repetir(&[], None, 3), None);
        assert_eq!(escolher_sem_repetir(&["a"], Some("a"), 9), Some("a"));
        for sorteio in 0..20 {
            assert_eq!(
                escolher_sem_repetir(&["a", "b"], Some("a"), sorteio),
                Some("b")
            );
            let x = escolher_sem_repetir(&["a", "b", "c"], Some("b"), sorteio);
            assert!(matches!(x, Some("a" | "c")), "{x:?}");
        }
        // Sem última, qualquer uma; o sorteio varre todas.
        let todas: std::collections::BTreeSet<_> = (0..6)
            .filter_map(|s| escolher_sem_repetir(&["a", "b", "c"], None, s))
            .collect();
        assert_eq!(todas.len(), 3);
    }

    #[test]
    fn so_diz_falas_aprovadas_e_mostra_a_legenda() {
        let (mut p, voz) = professor_falso();
        abrir_teste(&mut p);
        p.atualizar(0.0);
        assert_eq!(voz.pedidos(), ["Vamos começar."], "a hipótese não fala");
        assert_eq!(p.legenda(), Some("Vamos começar."));
        assert!(p.tem_falas_aprovadas());
        assert_eq!(p.aviso_de_voz(), None);
    }

    const ROTEIRO_SO_NAO_REVISADO: &str = r#"
formato_versao = 1

[[falas]]
id = "h1"
licao = "l1"
exercicio = "ex"
momento = "antes"
texto = "Esta é hipótese."
estado = "hipotese"

[[falas]]
id = "r1"
licao = "l1"
exercicio = "ex"
momento = "acerto"
texto = "Em revisão."
estado = "em_revisao"

[[falas]]
id = "x1"
licao = "l1"
exercicio = "ex"
momento = "erro"
texto = "Rejeitada."
estado = "rejeitada"
"#;

    #[test]
    fn com_a_preferencia_ligada_o_professor_diz_hipotese_com_selo_e_nunca_rejeitada() {
        let (mut p, voz) = professor_falso();
        assert!(p.usar_nao_revisado(), "padrão: ligado");
        p.abrir(
            "l1",
            "ex",
            Some(ler_roteiro(ROTEIRO_SO_NAO_REVISADO).expect("roteiro")),
        );
        p.atualizar(0.0);
        assert_eq!(voz.pedidos(), ["Esta é hipótese."]);
        assert_eq!(p.legenda(), Some("Esta é hipótese."));
        assert!(p.legenda_nao_revisada());
        assert!(p.tem_falas_para_dizer());
        assert!(!p.tem_falas_aprovadas());
        voz.terminar_a_fala();
        assert!(p.dizer(Momento::Acerto, None, false), "em revisão também");
        p.atualizar(1.0);
        assert_eq!(
            voz.pedidos().last().map(String::as_str),
            Some("Em revisão.")
        );
        assert!(p.legenda_nao_revisada());
        assert!(!p.dizer(Momento::Erro, None, false), "rejeitada nunca");
    }

    #[test]
    fn com_a_preferencia_desligada_so_as_aprovadas_falam() {
        let (mut p, voz) = professor_falso();
        p.definir_usar_nao_revisado(false);
        p.abrir(
            "l1",
            "ex",
            Some(ler_roteiro(ROTEIRO_SO_NAO_REVISADO).expect("roteiro")),
        );
        p.atualizar(0.0);
        assert!(voz.pedidos().is_empty());
        assert!(!p.dizer(Momento::Acerto, None, false));
        assert!(!p.tem_falas_para_dizer());
        assert_eq!(p.legenda(), None);
    }

    #[test]
    fn aprovada_tem_prioridade_e_nao_leva_selo() {
        let (mut p, voz) = professor_falso();
        abrir_teste(&mut p); // "antes": a aprovada a1 e a hipótese a2.
        for _ in 0..8 {
            voz.terminar_a_fala();
            p.atualizar(1.0);
            assert!(p.dizer(Momento::Antes, None, false));
            voz.terminar_a_fala();
            p.atualizar(2.0);
            assert_eq!(p.legenda(), Some("Vamos começar."));
            assert!(!p.legenda_nao_revisada());
        }
    }

    #[test]
    fn preferencia_de_conteudo_nao_revisado_persiste_sem_perder_a_da_fala() {
        let pasta = tempfile::tempdir().expect("pasta");
        let mut p = Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path()));
        assert!(p.usar_nao_revisado());
        p.definir_usar_nao_revisado(false);
        p.definir_ligado(false);
        let outro = Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path()));
        assert!(!outro.usar_nao_revisado());
        assert!(!outro.ligado());
        let mut p = outro;
        p.definir_ligado(true);
        let de_novo = Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path()));
        assert!(de_novo.ligado());
        assert!(
            !de_novo.usar_nao_revisado(),
            "ligar a fala não mexe na outra"
        );
        let mut p = de_novo;
        p.definir_usar_nao_revisado(true);
        assert!(
            Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path())).usar_nao_revisado()
        );
        // Arquivo antigo, só com `fala=`, mantém o padrão ligado.
        std::fs::write(
            pasta.path().join(ARQUIVO_PREFERENCIAS_PROFESSOR),
            "fala=0\n",
        )
        .expect("grava");
        let antigo = Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path()));
        assert!(!antigo.ligado());
        assert!(antigo.usar_nao_revisado());
    }

    #[test]
    fn nunca_repete_a_mesma_fala_em_seguida_no_mesmo_momento() {
        let (mut p, voz) = professor_falso();
        abrir_teste(&mut p);
        let mut t = 0.0;
        for _ in 0..30 {
            t += 1.0;
            voz.terminar_a_fala();
            p.atualizar(t);
            assert!(p.dizer(Momento::Acerto, None, false));
            voz.terminar_a_fala();
            p.atualizar(t + 0.5);
        }
        let ditas: Vec<String> = voz
            .pedidos()
            .into_iter()
            .filter(|t| t != "Vamos começar.")
            .collect();
        assert_eq!(ditas.len(), 30);
        for par in ditas.windows(2) {
            assert_ne!(par[0], par[1], "repetiu em seguida");
        }
        let distintas: std::collections::BTreeSet<_> = ditas.iter().collect();
        assert_eq!(distintas.len(), 3, "as três aparecem: {distintas:?}");
    }

    #[test]
    fn passo_so_fala_no_numero_certo_e_sem_fala_nao_diz_nada() {
        let (mut p, voz) = professor_falso();
        abrir_teste(&mut p);
        p.atualizar(1.0);
        voz.terminar_a_fala();
        assert!(!p.dizer(Momento::Passo, Some(1), false));
        assert!(!p.dizer(Momento::Erro, None, false));
        assert!(p.dizer(Momento::Passo, Some(2), false));
        p.atualizar(2.0);
        assert_eq!(
            voz.pedidos().last().map(String::as_str),
            Some("Agora o Mi.")
        );
    }

    #[test]
    fn fila_espera_a_voz_terminar_e_so_se_livre_nao_acumula() {
        let (mut p, voz) = professor_falso();
        abrir_teste(&mut p);
        p.atualizar(0.0);
        assert!(voz.falando());
        // Ainda falando o "antes": a de acerto espera na fila.
        assert!(p.dizer(Momento::Acerto, None, false));
        p.atualizar(0.1);
        assert_eq!(voz.pedidos().len(), 1);
        // Comentário opcional (erro) não entra na fila enquanto está ocupado.
        assert!(!p.dizer(Momento::Acerto, None, true));
        voz.terminar_a_fala();
        p.atualizar(0.2);
        assert_eq!(voz.pedidos().len(), 2);
        assert!(p.falando());
    }

    #[test]
    fn interruptor_desligado_cala_e_a_preferencia_vai_e_volta() {
        let pasta = tempfile::tempdir().expect("pasta");
        let voz = VozFalsa::nova();
        let mut p = Professor::novo(Box::new(voz.clone()), Some(pasta.path()));
        assert!(p.ligado(), "padrão: ligado");
        abrir_teste(&mut p);
        p.atualizar(0.0);
        assert_eq!(voz.pedidos().len(), 1);
        p.definir_ligado(false);
        assert_eq!(voz.vezes_que_parou(), 2, "abrir corta e desligar corta");
        assert_eq!(p.legenda(), None);
        assert!(!p.dizer(Momento::Acerto, None, false));
        assert!(!p.anunciar("Ouça e repita."));
        p.atualizar(1.0);
        assert_eq!(voz.pedidos().len(), 1, "nada novo");
        assert_eq!(p.aviso_de_voz(), None, "desligado, sem aviso");
        // Preferência gravada: outro professor nasce desligado.
        let outro = Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path()));
        assert!(!outro.ligado());
        let mut outro = outro;
        outro.definir_ligado(true);
        assert!(Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path())).ligado());
    }

    #[test]
    fn sem_voz_o_texto_aparece_e_o_aviso_diz_como_instalar() {
        let mut p = Professor::novo(Box::new(VozMuda::nova()), None);
        abrir_teste(&mut p);
        p.atualizar(0.0);
        assert_eq!(p.legenda(), Some("Vamos começar."));
        let aviso = p.aviso_de_voz().expect("aviso");
        assert!(aviso.contains("Piper"), "{aviso}");
        assert!(!p.com_voz());
        // A voz muda segura cada fala na tela pelo tempo estimado antes da próxima.
        assert!(p.dizer(Momento::Acerto, None, false));
        p.atualizar(0.5);
        assert_eq!(p.legenda(), Some("Vamos começar."));
        p.atualizar(10.0);
        assert!(matches!(
            p.legenda(),
            Some("Muito bem." | "Isso mesmo." | "Perfeito.")
        ));
        // Anúncio sem voz: só texto na tela, e quem chama usa a estimativa.
        assert!(!p.anunciar("Frase 1. Ouça e repita."));
        assert_eq!(p.legenda(), Some("Frase 1. Ouça e repita."));
    }

    #[test]
    fn anuncio_com_voz_corta_a_fila_e_diz_na_hora() {
        let (mut p, voz) = professor_falso();
        abrir_teste(&mut p);
        p.atualizar(0.0);
        assert!(p.dizer(Momento::Acerto, None, false));
        assert!(p.anunciar("Frase 2. Ouça e repita."));
        p.atualizar(1.0);
        assert_eq!(
            voz.pedidos(),
            ["Vamos começar.", "Frase 2. Ouça e repita."],
            "a fila foi descartada"
        );
        assert!(p.com_voz());
    }

    #[test]
    fn aplicar_ligado_muda_o_professor_sem_gravar_no_arquivo() {
        let pasta = tempfile::tempdir().expect("pasta");
        let mut p = Professor::novo(Box::new(VozFalsa::nova()), Some(pasta.path()));
        p.aplicar_ligado(false);
        assert!(!p.ligado());
        assert!(
            !pasta.path().join(ARQUIVO_PREFERENCIAS_PROFESSOR).exists(),
            "a escolha por Aula vai para o perfil, não para este arquivo"
        );
        p.aplicar_ligado(true);
        assert!(p.ligado());
    }
}
