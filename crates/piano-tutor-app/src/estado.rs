//! Estado e regras do app "Olá Piano Tutor", sem janela e sem GUI: tudo aqui é testável
//! por unidade. A casca (`bancada-casca`) só entra em `app.rs`.

/// Versão do aplicativo, mostrada na barra de status.
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
/// Commit do Piano Tutor em que o binário foi compilado (7 caracteres).
pub const COMMIT: &str = env!("PT_COMMIT");
/// Data do commit (AAAA-MM-DD), vazia sem git.
pub const DATA_COMMIT: &str = env!("PT_DATA_COMMIT");
/// Rev da bancada-casca usada no build (do `Cargo.lock`).
pub const BANCADA: &str = env!("PT_BANCADA");
/// Havia alterações não commitadas no build.
pub const SUJO: bool = matches!(env!("PT_SUJO").as_bytes(), b"1");

/// Identificação curta do build: versão, commit, alterações locais e rev da bancada-casca.
#[must_use]
pub fn identificacao() -> String {
    let sujo = if SUJO { "+alterações" } else { "" };
    let data = if DATA_COMMIT.is_empty() {
        String::new()
    } else {
        format!(" de {DATA_COMMIT}")
    };
    format!("{VERSAO} · {COMMIT}{sujo}{data} · bancada {BANCADA}")
}

use crate::dedos::NomenclaturaDedos;

/// Um tema oferecido ao usuário, lido do catálogo da casca: os dez do Design System e os oito
/// Temas de compatibilidade do Piano (`dados/temas.json`, mesmos ids de antes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemaApp {
    pub id: &'static str,
    pub nome: &'static str,
    /// Família do catálogo (`bancada`, `estudio`… nos do Design System; a `family` do
    /// `temas.json` nos de compatibilidade).
    pub familia: &'static str,
    /// Tema de compatibilidade do Piano (sem tema do Design System por trás).
    pub compatibilidade: bool,
}

impl TemaApp {
    /// Tema de contraste AAA (grupo próprio na aba Exibir), do Piano ou do Design System.
    pub fn alto_contraste(&self) -> bool {
        self.familia == FAMILIA_ALTO_CONTRASTE || self.familia == FAMILIA_ALTO_CONTRASTE_DS
    }
}

/// Família dos temas de contraste AAA do Piano (grupo próprio na aba Exibir).
pub const FAMILIA_ALTO_CONTRASTE: &str = "Alto contraste";
/// A mesma família no Design System.
const FAMILIA_ALTO_CONTRASTE_DS: &str = "alto-contraste";

/// O tema com que o app abre e ao qual volta um id desconhecido (Tema de compatibilidade).
pub const TEMA_PADRAO: &str = "grafite";

/// O catálogo de temas que a casca monta com o `tokens.json`/`temas.json` do app (modo de
/// compatibilidade): é a fonte única da lista de temas do app.
pub fn catalogo() -> &'static bancada_casca::tema::CatalogoDeTemas {
    static CATALOGO: std::sync::OnceLock<bancada_casca::tema::CatalogoDeTemas> =
        std::sync::OnceLock::new();
    CATALOGO.get_or_init(|| {
        bancada_casca::tema::CatalogoDeTemas::com_design_system(
            bancada_casca::tema::CatalogoDeTemas::ler(crate::TOKENS_JSON, crate::TEMAS_JSON)
                .expect("tokens.json e temas.json do app são válidos"),
        )
    })
}

/// Os temas, na ordem em que "Alternar tema" os percorre: a do catálogo da casca (Design System
/// primeiro, depois os de compatibilidade do Piano).
pub fn temas() -> &'static [TemaApp] {
    static TEMAS: std::sync::OnceLock<Vec<TemaApp>> = std::sync::OnceLock::new();
    TEMAS.get_or_init(|| {
        catalogo()
            .temas()
            .iter()
            .map(|t| TemaApp {
                id: t.id.as_str(),
                nome: t.nome.as_str(),
                familia: t.familia.as_str(),
                compatibilidade: t.ds.is_none(),
            })
            .collect()
    })
}

fn indice_do_tema(id: &str) -> Option<usize> {
    temas().iter().position(|t| t.id == id)
}

/// Rota da tela Espelho do teclado (F02).
pub const ROTA_TECLADO: &str = "teclado";

/// Rota do painel Monitor MIDI (F01).
pub const ROTA_MONITOR: &str = "monitor-midi";

/// Rota da tela Timbres (F03).
pub const ROTA_TIMBRES: &str = "timbres";

/// Rota da calibração do teclado (F01).
pub const ROTA_CALIBRACAO: &str = "calibracao";

/// Rota de Ritmos (F08, F09).
pub const ROTA_RITMOS: &str = "ritmos";

/// Rota da Partitura (F07).
pub const ROTA_PARTITURA: &str = "partitura";

/// Rota de Gravação (F06).
pub const ROTA_GRAVACAO: &str = "gravacao";

/// Rota de Exercícios (F05).
pub const ROTA_EXERCICIOS: &str = "exercicios";

/// Rota de Acordes e escalas (F04).
pub const ROTA_ACORDES: &str = "acordes";

/// Rota da Leitura de partitura (treino de leitura na pauta dupla).
pub const ROTA_LEITURA: &str = "leitura";

/// Rota do treino de tocar de Ouvido.
pub const ROTA_OUVIDO: &str = "ouvido";

/// Rota dos Cursos (M4): Curso de fábrica e Cursos de tutor instalados.
pub const ROTA_CURSOS: &str = "cursos";

/// O que o app pede à casca depois de executar uma ação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Efeito {
    TrocarTema(&'static str),
    AbrirRota(&'static str),
    /// All-notes-off imediato no motor de áudio (e Espelho limpo).
    Panico,
    /// Nova nomenclatura dos dedos: o app a leva ao teclado e salva nas preferências.
    TrocarDedos(NomenclaturaDedos),
}

/// Ids das ações do app (prefixo `piano.`). As da casca (`casca.*`) ficam com a casca.
pub mod ids {
    pub const TEMA_ALTERNAR: &str = "piano.tema.alternar";
    pub const PREFIXO_TEMA: &str = "piano.tema.";
    pub const SOBRE: &str = "piano.sobre";
    pub const MONITOR_MIDI: &str = "piano.monitor-midi";
    pub const TECLADO_61: &str = "piano.teclado-61";
    pub const TIMBRES: &str = "piano.timbres";
    pub const PANICO: &str = "piano.panico";
    pub const CALIBRACAO: &str = "piano.calibracao";
    pub const RITMOS: &str = "piano.ritmos";
    pub const ACORDES: &str = "piano.acordes";
    pub const LEITURA: &str = "piano.leitura";
    pub const OUVIDO: &str = "piano.ouvido";
    pub const EXERCICIOS: &str = "piano.exercicios";
    pub const GRAVACAO: &str = "piano.gravacao";
    pub const PARTITURA: &str = "piano.partitura";
    pub const CURSOS: &str = "piano.cursos";
    pub const PREFIXO_DEDOS: &str = "piano.dedos.";

    /// Id da ação que escolhe a nomenclatura dos dedos (`piano.dedos.numeros` etc.).
    pub fn dedos(n: crate::dedos::NomenclaturaDedos) -> String {
        format!("{PREFIXO_DEDOS}{}", n.chave())
    }

    /// Id da ação que escolhe um tema específico.
    pub fn tema(id_do_tema: &str) -> String {
        format!("{PREFIXO_TEMA}{id_do_tema}")
    }
}

/// Estado do app (independente da janela).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstadoApp {
    tema: usize,
    ribbon_recolhido: bool,
    dedos: NomenclaturaDedos,
}

impl Default for EstadoApp {
    fn default() -> Self {
        Self::novo()
    }
}

impl EstadoApp {
    pub fn novo() -> Self {
        Self {
            tema: indice_do_tema(TEMA_PADRAO).unwrap_or(0),
            ribbon_recolhido: false,
            dedos: NomenclaturaDedos::Numeros,
        }
    }

    pub fn tema_atual(&self) -> TemaApp {
        temas()[self.tema]
    }

    /// Nomenclatura dos dedos em uso (marcada no Ribbon).
    pub fn nomenclatura_dedos(&self) -> NomenclaturaDedos {
        self.dedos
    }

    pub fn definir_nomenclatura_dedos(&mut self, n: NomenclaturaDedos) {
        self.dedos = n;
    }

    pub fn ribbon_recolhido(&self) -> bool {
        self.ribbon_recolhido
    }

    /// Escolhe um tema pelo id. Devolve `false` (sem mudar nada) se o id não existe.
    pub fn definir_tema(&mut self, id: &str) -> bool {
        match indice_do_tema(id) {
            Some(i) => {
                self.tema = i;
                true
            }
            None => false,
        }
    }

    /// Passa ao próximo tema da lista, voltando ao primeiro depois do último.
    pub fn alternar_tema(&mut self) -> TemaApp {
        self.tema = (self.tema + 1) % temas().len();
        self.tema_atual()
    }

    /// Espelha o que a casca informou (tema e Ribbon podem mudar por outros caminhos, como
    /// Ctrl+F1 ou as opções de aparência). Tema desconhecido é ignorado.
    pub fn sincronizar(&mut self, tema_id: &str, ribbon_recolhido: bool) {
        self.definir_tema(tema_id);
        self.ribbon_recolhido = ribbon_recolhido;
    }

    /// Executa uma ação do app e diz o que pedir à casca. Id desconhecido não faz nada.
    pub fn executar(&mut self, id: &str) -> Option<Efeito> {
        if id == ids::TEMA_ALTERNAR {
            return Some(Efeito::TrocarTema(self.alternar_tema().id));
        }
        if id == ids::SOBRE {
            return Some(Efeito::AbrirRota("sobre"));
        }
        if id == ids::TECLADO_61 {
            return Some(Efeito::AbrirRota(ROTA_TECLADO));
        }
        if id == ids::MONITOR_MIDI {
            return Some(Efeito::AbrirRota(ROTA_MONITOR));
        }
        if id == ids::TIMBRES {
            return Some(Efeito::AbrirRota(ROTA_TIMBRES));
        }
        if id == ids::CALIBRACAO {
            return Some(Efeito::AbrirRota(ROTA_CALIBRACAO));
        }
        if id == ids::RITMOS {
            return Some(Efeito::AbrirRota(ROTA_RITMOS));
        }
        if id == ids::PARTITURA {
            return Some(Efeito::AbrirRota(ROTA_PARTITURA));
        }
        if id == ids::GRAVACAO {
            return Some(Efeito::AbrirRota(ROTA_GRAVACAO));
        }
        if id == ids::EXERCICIOS {
            return Some(Efeito::AbrirRota(ROTA_EXERCICIOS));
        }
        if id == ids::CURSOS {
            return Some(Efeito::AbrirRota(ROTA_CURSOS));
        }
        if id == ids::ACORDES {
            return Some(Efeito::AbrirRota(ROTA_ACORDES));
        }
        if id == ids::LEITURA {
            return Some(Efeito::AbrirRota(ROTA_LEITURA));
        }
        if id == ids::OUVIDO {
            return Some(Efeito::AbrirRota(ROTA_OUVIDO));
        }
        if id == ids::PANICO {
            return Some(Efeito::Panico);
        }
        if let Some(chave) = id.strip_prefix(ids::PREFIXO_DEDOS) {
            let n = NomenclaturaDedos::de_chave(chave)?;
            self.dedos = n;
            return Some(Efeito::TrocarDedos(n));
        }
        let id_do_tema = id.strip_prefix(ids::PREFIXO_TEMA)?;
        if self.definir_tema(id_do_tema) {
            Some(Efeito::TrocarTema(self.tema_atual().id))
        } else {
            None
        }
    }

    /// Textos da barra de status que dependem só deste estado: versão, Ribbon e tema. Os de
    /// MIDI e áudio vêm do Monitor e do serviço de som.
    pub fn textos_de_status(&self) -> [String; 3] {
        [
            format!("Piano Tutor {}", identificacao()),
            if self.ribbon_recolhido {
                "Ribbon: recolhido".to_owned()
            } else {
                "Ribbon: expandido".to_owned()
            },
            format!("Tema: {}", self.tema_atual().nome),
        ]
    }
}

/// Parágrafos da página inicial (central).
pub const BOAS_VINDAS: [&str; 5] = [
    "Marco M1: teclado físico, MIDI, Espelho e som, no Linux.",
    "Monitor MIDI: escolha a porta do teclado, conecte e acompanhe os eventos e o log da sessão. Sem dispositivo, o teclado de 61 teclas funciona em simulação (mouse e teclado do PC).",
    "Timbres: SoundFont, piano ou segundo timbre, volume e Pânico (Ctrl+. corta todo o som).",
    "Ctrl+F1 recolhe ou expande o Ribbon. Ctrl+T alterna o tema. Ctrl+K abre a paleta de ações.",
    "A aba Exibir tem os dez temas da Bancada e os oito clássicos do Piano (Grafite, Executivo, Noite, Claro, Ébano e os três de Alto contraste AAA).",
];

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeca_no_primeiro_tema_com_ribbon_expandido() {
        let e = EstadoApp::novo();
        assert_eq!(e.tema_atual().id, "grafite");
        assert!(!e.ribbon_recolhido());
    }

    #[test]
    fn alternar_tema_percorre_todos_e_volta_ao_primeiro() {
        let mut e = EstadoApp::novo();
        let vistos: Vec<&str> = (0..temas().len()).map(|_| e.alternar_tema().id).collect();
        assert_eq!(
            &vistos[..7],
            &[
                "executivo",
                "noite",
                "claro",
                "ebano",
                "contraste-claro",
                "contraste-escuro",
                "contraste-ambar",
            ]
        );
        // Depois dos clássicos do Piano, os dez do Design System, e de volta ao Grafite.
        assert!(vistos[7..17].iter().all(|id| {
            !temas()
                .iter()
                .find(|t| t.id == *id)
                .expect("no catálogo")
                .compatibilidade
        }));
        assert_eq!(vistos[17], "grafite");
        assert_eq!(e.tema_atual().id, "grafite");
    }

    #[test]
    fn ha_pelo_menos_dois_temas_com_ids_e_nomes_unicos() {
        assert!(temas().len() >= 2);
        for (i, a) in temas().iter().enumerate() {
            for b in &temas()[i + 1..] {
                assert_ne!(a.id, b.id);
                assert_ne!(a.nome, b.nome);
            }
        }
    }

    #[test]
    fn catalogo_tem_os_dez_do_design_system_e_os_oito_do_piano_com_os_mesmos_ids() {
        let ds = temas().iter().filter(|t| !t.compatibilidade).count();
        let piano: Vec<&str> = temas()
            .iter()
            .filter(|t| t.compatibilidade)
            .map(|t| t.id)
            .collect();
        assert_eq!(ds, 10);
        assert_eq!(
            piano,
            vec![
                "grafite",
                "executivo",
                "noite",
                "claro",
                "ebano",
                "contraste-claro",
                "contraste-escuro",
                "contraste-ambar"
            ]
        );
    }

    #[test]
    fn definir_tema_desconhecido_nao_muda_nada() {
        let mut e = EstadoApp::novo();
        assert!(e.definir_tema("claro"));
        assert!(!e.definir_tema("inexistente"));
        assert_eq!(e.tema_atual().id, "claro");
    }

    #[test]
    fn executar_acao_de_tema_pede_a_troca_a_casca() {
        let mut e = EstadoApp::novo();
        assert_eq!(
            e.executar(&ids::tema("ebano")),
            Some(Efeito::TrocarTema("ebano"))
        );
        assert_eq!(e.tema_atual().id, "ebano");
        assert_eq!(
            e.executar(ids::TEMA_ALTERNAR),
            Some(Efeito::TrocarTema("contraste-claro"))
        );
        assert_eq!(e.executar("piano.tema.inexistente"), None);
        assert_eq!(e.tema_atual().id, "contraste-claro");
    }

    #[test]
    fn acoes_desconhecidas_nao_fazem_nada() {
        let mut e = EstadoApp::novo();
        let antes = e.clone();
        for id in ["piano.inexistente", "casca.ribbon.recolher", ""] {
            assert_eq!(e.executar(id), None, "{id}");
        }
        assert_eq!(e, antes);
    }

    #[test]
    fn teclado_61_abre_a_rota_do_espelho() {
        let mut e = EstadoApp::novo();
        assert_eq!(
            e.executar(ids::TECLADO_61),
            Some(Efeito::AbrirRota("teclado"))
        );
        assert_eq!(ROTA_TECLADO, "teclado");
    }

    #[test]
    fn monitor_timbres_e_panico_tem_efeito() {
        let mut e = EstadoApp::novo();
        assert_eq!(
            e.executar(ids::MONITOR_MIDI),
            Some(Efeito::AbrirRota(ROTA_MONITOR))
        );
        assert_eq!(
            e.executar(ids::TIMBRES),
            Some(Efeito::AbrirRota(ROTA_TIMBRES))
        );
        assert_eq!(e.executar(ids::PANICO), Some(Efeito::Panico));
    }

    #[test]
    fn sobre_abre_a_rota_sobre() {
        let mut e = EstadoApp::novo();
        assert_eq!(e.executar(ids::SOBRE), Some(Efeito::AbrirRota("sobre")));
    }

    #[test]
    fn sincronizar_espelha_tema_e_ribbon_da_casca() {
        let mut e = EstadoApp::novo();
        e.sincronizar("claro", true);
        assert_eq!(e.tema_atual().id, "claro");
        assert!(e.ribbon_recolhido());
        e.sincronizar("tema-que-nao-existe", false);
        assert_eq!(e.tema_atual().id, "claro", "tema desconhecido é ignorado");
        assert!(!e.ribbon_recolhido());
    }

    #[test]
    fn status_mostra_versao_ribbon_e_tema() {
        let t = EstadoApp::novo().textos_de_status();
        assert_eq!(t[0], format!("Piano Tutor {}", identificacao()));
        assert!(t[0].contains(VERSAO));
        assert!(t[0].contains(COMMIT));
        assert!(t[0].contains(&format!("bancada {BANCADA}")));
        assert_eq!(t[1], "Ribbon: expandido");
        assert_eq!(t[2], "Tema: Grafite");
    }

    #[test]
    fn identificacao_tem_commit_e_bancada_reais() {
        assert!(!COMMIT.is_empty());
        assert_ne!(
            BANCADA, "?",
            "rev da bancada-casca não achada no Cargo.lock"
        );
        assert!(BANCADA.len() == 7 || BANCADA == "local", "{BANCADA}");
        assert_eq!(SUJO, identificacao().contains("+alterações"));
    }

    #[test]
    fn status_acompanha_ribbon_recolhido_e_tema() {
        let mut e = EstadoApp::novo();
        e.sincronizar("ebano", true);
        let t = e.textos_de_status();
        assert_eq!(t[1], "Ribbon: recolhido");
        assert_eq!(t[2], "Tema: Ébano");
    }
}
