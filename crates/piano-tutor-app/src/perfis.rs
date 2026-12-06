//! Perfis de preferências em SQLite (ADR-0010, ADR-0019): `~/.local/share/piano-tutor/piano-tutor.sqlite`.
//!
//! - As preferências moram na tabela `ui_preferencia` do `bancada-preferencias`
//!   ([`ArmazenamentoSqlite`] sobre o **mesmo** banco dos perfis): cada valor tem GUID,
//!   propriedade, versão e escopo. Cada **perfil** do Piano é um perfil do `bancada-preferencias`
//!   (`perfil-<id>`); a porta MIDI e o SoundFont são da **máquina** (perfil `maquina`, escopo
//!   `Dispositivo`) e não mudam com o perfil.
//! - Para o resto do app nada mudou: cada **seção** (`som`, `exibicao`, `partitura`, `tema`,
//!   `casca`, `tela.*`, por Curso...) continua lida e gravada como texto. Por dentro:
//!   - `som`, `exibicao`, `partitura`: um mapa `chave → valor` por seção (escopo `App` do perfil);
//!   - `tema`: a mesma chave `TEMA_DA_UI` da casca (escopo `App`), sem cópia própria;
//!   - `casca`: o JSON de `bancada_casca::Preferencias` aberto campo a campo nos GUIDs da casca
//!     ([`MapaDeLegado::casca`]); o que o mapa não cobre (formato novo do 2.0, `rolagem`,
//!     `largura_menu`...) vai num objeto de extras do Piano;
//!   - as demais (retratos das telas, aulas vistas e "Professor fala" por Curso): texto em escopo
//!     `Documento`, cujo id é o nome da seção.
//! - O perfil **De fábrica** existe sempre, não tem linhas e não pode ser alterado, renomeado
//!   nem apagado: escolhê-lo devolve tudo ao padrão. Mudar uma preferência com ele ativo cria
//!   (ou reusa) o perfil "Meu perfil" e passa a gravar nele.
//! - Toda gravação persiste na hora (descarga síncrona): fechar o app nunca perde preferência.
//! - Migração de mão única na primeira abertura de um banco antigo: as seções `chave=valor` da
//!   tabela `preferencias` de todos os perfis viram linhas de `ui_preferencia` (o JSON da casca
//!   via [`MapaDeLegado::casca`]) e a tabela antiga é renomeada para `preferencias_v1`, como
//!   cópia de segurança que nada mais lê.
//! - Os antigos `preferencias*.txt` (de antes dos perfis) continuam importados uma vez.

use bancada_armazem::{Armazem, Escada, LinhaDeBase, Migracao};
use bancada_preferencias::{
    ArmazenamentoSqlite, ConfigSqlite, Declaracao, Escopo, EscopoBase, Guid,
    MIGRACAO_UI_PREFERENCIA, MapaDeLegado, Persistente, RegistroDePreferencias, RelogioDoSistema,
    bloquear, casca as pcasca,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Arquivo do banco, na pasta de dados do usuário.
pub const ARQUIVO_BANCO: &str = "piano-tutor.sqlite";
/// Nome do perfil fixo com os padrões.
pub const NOME_FABRICA: &str = "De fábrica";
/// Nome do perfil criado sozinho na primeira mudança feita sobre o de fábrica.
pub const NOME_PESSOAL: &str = "Meu perfil";
/// Versão do esquema (tabela `meta`, chave `esquema`); o `user_version` do SQLite segue a escada.
pub const VERSAO_ESQUEMA: i64 = 2;
/// Maior texto aceito numa seção (as seções reais têm poucas centenas de bytes).
const MAX_VALOR: usize = 16 * 1024;
/// Id do app no `bancada-preferencias`.
pub const APP_ID: &str = "piano-tutor";
/// Perfil do `bancada-preferencias` das preferências da máquina.
const PERFIL_MAQUINA: &str = "maquina";
/// Id do dispositivo: esta instalação.
const DISPOSITIVO_LOCAL: &str = "local";
/// Tabela antiga, renomeada na migração (cópia de segurança).
pub const TABELA_V1: &str = "preferencias_v1";

/// Seções de preferências.
pub mod secoes {
    pub const SOM: &str = "som";
    pub const EXIBICAO: &str = "exibicao";
    pub const PARTITURA: &str = "partitura";
    pub const TEMA: &str = "tema";
    /// Preferências da janela (tema, densidade, escala, Ribbon, painéis, tela cheia), em JSON.
    pub const CASCA: &str = "casca";

    /// Prefixo das seções do "Professor fala" por Aula: uma seção por Curso.
    pub const PREFIXO_PROFESSOR_FALA: &str = "professor.fala.";

    /// Prefixo das seções da Aula vista: uma seção por Curso.
    pub const PREFIXO_AULAS_VISTAS: &str = "aulas.vistas.";

    /// A seção do tempo assistido e das marcas de Aula vista do Curso `curso`.
    pub fn aulas_vistas(curso: &str) -> String {
        format!("{PREFIXO_AULAS_VISTAS}{curso}")
    }

    /// A seção do "Professor fala" por Aula (por Lição, no Curso de fábrica) do Curso `curso`.
    pub fn professor_fala(curso: &str) -> String {
        format!("{PREFIXO_PROFESSOR_FALA}{curso}")
    }
}

/// Arquivos de texto antigos importados na primeira abertura: (seção, arquivo).
pub const LEGADO: [(&str, &str); 3] = [
    (secoes::SOM, "preferencias.txt"),
    (secoes::EXIBICAO, "preferencias-exibicao.txt"),
    (secoes::PARTITURA, "preferencias-partitura.txt"),
];

// ---- declarações (GUIDs fixos: nunca mudar) ---------------------------------------------------

fn mapa_vazio() -> BTreeMap<String, String> {
    BTreeMap::new()
}
fn texto_vazio() -> String {
    String::new()
}
fn nenhum() -> Option<String> {
    None
}
fn objeto_vazio() -> Value {
    Value::Object(Map::new())
}
fn sempre<T>(_: &T) -> bool {
    true
}
fn eh_objeto(v: &Value) -> bool {
    v.is_object()
}

/// Seção `som`: timbre, volume e teclado.
pub const SOM: Declaracao<BTreeMap<String, String>> = Declaracao::nova(
    Guid::de_u128(0x389c_8820_00d4_48ea_94cf_9d53_f0e1_edd2),
    "valores",
    1,
    mapa_vazio,
    sempre,
);
/// Seção `exibicao`.
pub const EXIBICAO: Declaracao<BTreeMap<String, String>> = Declaracao::nova(
    Guid::de_u128(0xb7d9_6864_05a9_4de4_bd09_d806_0065_4a1a),
    "valores",
    1,
    mapa_vazio,
    sempre,
);
/// Seção `partitura`.
pub const PARTITURA: Declaracao<BTreeMap<String, String>> = Declaracao::nova(
    Guid::de_u128(0xbff8_4213_ee5d_4dc9_89d0_db53_004a_72c0),
    "valores",
    1,
    mapa_vazio,
    sempre,
);
/// Seções em texto (retratos das telas, por Curso...), em escopo `Documento` = nome da seção.
pub const SECAO_EM_TEXTO: Declaracao<String> = Declaracao::nova(
    Guid::de_u128(0x4d92_f432_4015_49f2_adae_670a_06e6_b762),
    "texto",
    1,
    texto_vazio,
    sempre,
);
/// Campos do JSON da casca que o [`MapaDeLegado::casca`] não cobre.
pub const CASCA_EXTRAS: Declaracao<Value> = Declaracao::nova(
    Guid::de_u128(0xcdfb_d753_360d_43a5_97af_7a78_a3da_fe3d),
    "extras",
    1,
    objeto_vazio,
    eh_objeto,
);
/// Porta MIDI escolhida (máquina).
pub const PORTA_MIDI: Declaracao<Option<String>> = Declaracao::nova(
    Guid::de_u128(0x15eb_5090_cfda_44f6_8d38_a9b5_62de_acb9),
    "porta",
    1,
    nenhum,
    sempre,
);
/// SoundFont carregado (máquina): caminho do `.sf2`.
pub const SOUNDFONT: Declaracao<Option<String>> = Declaracao::nova(
    Guid::de_u128(0xa4df_07cd_6218_4a3d_a52a_7b69_7322_2815),
    "caminho",
    1,
    nenhum,
    sempre,
);

fn registro() -> Arc<RegistroDePreferencias> {
    let mut r = RegistroDePreferencias::novo();
    pcasca::registrar(&mut r).expect("declarações da casca");
    for d in [SOM, EXIBICAO, PARTITURA] {
        r.registrar(&d).expect("declaração de seção");
    }
    r.registrar(&SECAO_EM_TEXTO).expect("declaração de texto");
    r.registrar(&CASCA_EXTRAS).expect("extras da casca");
    for d in [PORTA_MIDI, SOUNDFONT] {
        r.registrar(&d).expect("declaração da máquina");
    }
    Arc::new(r)
}

/// Um campo da casca como JSON cru: a chave é a mesma da declaração tipada da casca.
fn campo_da_casca(regra: &bancada_preferencias::RegraDeLegado) -> Declaracao<Value> {
    fn nulo() -> Value {
        Value::Null
    }
    Declaracao::nova(regra.guid, regra.propriedade, regra.versao, nulo, sempre)
}

/// Formato do JSON da casca que este banco devolve (o do Bancada 2.0).
const FORMATO_CASCA: u64 = 2;
/// Campos da casca que não se guardam: o `formato` (sempre o atual) e os efêmeros do mapa.
fn campo_sem_guarda(mapa: &MapaDeLegado, campo: &str) -> bool {
    campo == "formato" || mapa.ignorados_de_proposito.contains(&campo)
}

// ---- esquema ---------------------------------------------------------------------------------

const SQL_V1: &str = "
CREATE TABLE IF NOT EXISTS meta (chave TEXT PRIMARY KEY, valor TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS perfis (
    id INTEGER PRIMARY KEY,
    nome TEXT NOT NULL UNIQUE,
    de_fabrica INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS preferencias (
    perfil INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
    secao TEXT NOT NULL,
    valor TEXT NOT NULL,
    PRIMARY KEY (perfil, secao)
);
";

const MIGRACOES: &[Migracao] = &[
    Migracao::sql("perfis e seções chave=valor", SQL_V1),
    MIGRACAO_UI_PREFERENCIA,
];

/// Bancos de antes da escada (sem `user_version`) já têm o esquema da migração 1.
const ESCADA: Escada<'static> = Escada::nova(MIGRACOES)
    .com_linha_de_base(LinhaDeBase::nova(1, &["meta", "perfis", "preferencias"]));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Perfil {
    pub id: i64,
    pub nome: String,
    pub de_fabrica: bool,
}

/// O que uma gravação fez com os perfis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gravacao {
    /// Gravou no perfil ativo.
    NoAtivo,
    /// O ativo era o de fábrica: criou ou reusou "Meu perfil", ativou e gravou nele.
    CriouPessoal,
    /// O valor já era esse; nada mudou.
    SemMudanca,
}

pub type Resultado<T> = Result<T, String>;

fn erro(e: impl std::fmt::Display) -> String {
    format!("banco de preferências: {e}")
}

fn perfil_id(id: i64) -> String {
    format!("perfil-{id}")
}

/// Como uma seção mora no `bancada-preferencias`.
enum Forma {
    Mapa(Declaracao<BTreeMap<String, String>>),
    Texto(Declaracao<String>),
    Casca,
    Documento,
}

fn forma(secao: &str) -> Forma {
    match secao {
        secoes::SOM => Forma::Mapa(SOM),
        secoes::EXIBICAO => Forma::Mapa(EXIBICAO),
        secoes::PARTITURA => Forma::Mapa(PARTITURA),
        // Uma chave só para o tema: a da casca (o mesmo campo `tema` do JSON dela).
        secoes::TEMA => Forma::Texto(pcasca::TEMA_DA_UI),
        secoes::CASCA => Forma::Casca,
        _ => Forma::Documento,
    }
}

/// `chave=valor` por linha → mapa (linhas sem `=` não têm valor; os leitores já as ignoram).
fn mapa_de_texto(texto: &str) -> BTreeMap<String, String> {
    texto
        .lines()
        .filter_map(|l| l.trim().split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn texto_de_mapa(mapa: &BTreeMap<String, String>) -> String {
    mapa.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
}

/// Conexão com o banco de perfis e preferências.
pub struct BancoPreferencias {
    interno: RefCell<Interno>,
}

struct Interno {
    /// Preferências do perfil ativo; o `Armazem` dele é também a conexão dos perfis.
    prefs: Persistente<ArmazenamentoSqlite>,
    /// Preferências da máquina (outra conexão ao mesmo arquivo).
    maquina: Persistente<ArmazenamentoSqlite>,
}

impl std::fmt::Debug for BancoPreferencias {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BancoPreferencias").finish_non_exhaustive()
    }
}

fn abrir_armazem(caminho: Option<&Path>) -> Resultado<Armazem> {
    let pragmas = ConfigSqlite::default().pragmas;
    let mut a = match caminho {
        Some(c) => Armazem::abrir(c, &pragmas),
        None => Armazem::em_memoria(&pragmas),
    }
    .map_err(erro)?;
    a.migrar(&ESCADA).map_err(erro)?;
    Ok(a)
}

fn abrir_persistente(armazem: Armazem, perfil: String) -> Persistente<ArmazenamentoSqlite> {
    bloquear(Persistente::abrir(
        ArmazenamentoSqlite::de_armazem(armazem, ConfigSqlite::default()),
        EscopoBase::novo(APP_ID, perfil),
        registro(),
        Arc::new(RelogioDoSistema),
    ))
}

impl BancoPreferencias {
    /// Abre (ou cria) o banco em `caminho`; migra um banco antigo na primeira vez.
    pub fn abrir(caminho: &Path) -> Resultado<Self> {
        if let Some(p) = caminho.parent() {
            std::fs::create_dir_all(p).map_err(erro)?;
        }
        Self::preparar(abrir_armazem(Some(caminho))?, abrir_armazem(Some(caminho))?)
    }

    /// Banco só na memória (testes e quando não há pasta de dados).
    pub fn em_memoria() -> Resultado<Self> {
        Self::preparar(abrir_armazem(None)?, abrir_armazem(None)?)
    }

    fn preparar(principal: Armazem, maquina: Armazem) -> Resultado<Self> {
        let conn = principal.conexao();
        let tem_fabrica: Option<i64> = conn
            .query_row("SELECT id FROM perfis WHERE de_fabrica = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(erro)?;
        if tem_fabrica.is_none() {
            conn.execute(
                "INSERT INTO perfis (nome, de_fabrica) VALUES (?1, 1)",
                params![NOME_FABRICA],
            )
            .map_err(erro)?;
        }
        definir_meta(conn, "esquema", &VERSAO_ESQUEMA.to_string())?;
        let ativo = ativo_em(conn)?;
        let mut interno = Interno {
            prefs: abrir_persistente(principal, perfil_id(ativo.id)),
            maquina: abrir_persistente(maquina, PERFIL_MAQUINA.to_owned()),
        };
        interno.migrar_secoes_v1()?;
        Ok(Self {
            interno: RefCell::new(interno),
        })
    }

    fn com<T>(&self, f: impl FnOnce(&mut Interno) -> Resultado<T>) -> Resultado<T> {
        f(&mut self.interno.borrow_mut())
    }

    /// Todos os perfis, o de fábrica primeiro e os demais por nome.
    pub fn perfis(&self) -> Resultado<Vec<Perfil>> {
        self.com(|i| perfis_em(i.conn()?))
    }

    /// Perfil em uso (o de fábrica se nada foi escolhido ou o escolhido sumiu).
    pub fn ativo(&self) -> Resultado<Perfil> {
        self.com(|i| ativo_em(i.conn()?))
    }

    pub fn ativar(&self, id: i64) -> Resultado<Perfil> {
        self.com(|i| i.ativar(id))
    }

    /// Cria um perfil novo com as preferências de `copiar_de` (o de fábrica = tudo no padrão).
    pub fn criar(&self, nome: &str, copiar_de: i64) -> Resultado<Perfil> {
        self.com(|i| i.criar(nome, copiar_de))
    }

    pub fn renomear(&self, id: i64, nome: &str) -> Resultado<()> {
        self.com(|i| {
            let nome = nome_valido(nome)?;
            let conn = i.conn()?;
            let p = perfil_em(conn, id)?.ok_or_else(|| format!("perfil {id} não existe"))?;
            if p.de_fabrica {
                return Err("O perfil de fábrica não pode ser renomeado.".to_owned());
            }
            if perfis_em(conn)?
                .iter()
                .any(|o| o.nome == nome && o.id != id)
            {
                return Err(format!("Já existe um perfil chamado \"{nome}\"."));
            }
            conn.execute(
                "UPDATE perfis SET nome = ?1 WHERE id = ?2",
                params![nome, id],
            )
            .map(|_| ())
            .map_err(erro)
        })
    }

    /// Apaga um perfil (nunca o de fábrica). Se era o ativo, o de fábrica passa a valer.
    pub fn apagar(&self, id: i64) -> Resultado<()> {
        self.com(|i| i.apagar(id))
    }

    /// Texto da seção no perfil ativo (`None` = padrão).
    pub fn ler(&self, secao: &str) -> Resultado<Option<String>> {
        Ok(self.interno.borrow().ler(secao))
    }

    /// Grava a seção no perfil ativo. Sobre o de fábrica, grava em "Meu perfil" (criado se
    /// preciso, com os padrões) e o ativa.
    pub fn gravar(&self, secao: &str, valor: &str) -> Resultado<Gravacao> {
        self.com(|i| i.gravar(secao, valor))
    }

    /// Porta MIDI escolhida nesta máquina (vale para todos os perfis).
    pub fn porta_midi(&self) -> Option<String> {
        self.interno.borrow().maquina_ler(&PORTA_MIDI)
    }

    /// Lembra (ou esquece, com `None`) a porta MIDI desta máquina.
    pub fn definir_porta_midi(&self, porta: Option<&str>) -> Resultado<()> {
        self.com(|i| i.maquina_gravar(&PORTA_MIDI, porta))
    }

    /// SoundFont carregado nesta máquina (vale para todos os perfis).
    pub fn soundfont(&self) -> Option<String> {
        self.interno.borrow().maquina_ler(&SOUNDFONT)
    }

    /// Lembra (ou esquece, com `None`) o SoundFont desta máquina.
    pub fn definir_soundfont(&self, caminho: Option<&str>) -> Resultado<()> {
        self.com(|i| i.maquina_gravar(&SOUNDFONT, caminho))
    }

    /// Primeira abertura: se ainda só existe o de fábrica e há `preferencias*.txt` antigos em
    /// `pasta`, cria "Meu perfil" com eles e o ativa. Devolve quantas seções importou.
    pub fn importar_legado(&self, pasta: &Path) -> Resultado<usize> {
        self.com(|i| {
            if meta_em(i.conn()?, "legado_importado")?.is_some() {
                return Ok(0);
            }
            let mut n = 0;
            if perfis_em(i.conn()?)?.iter().all(|p| p.de_fabrica) {
                for (secao, arquivo) in LEGADO {
                    let Ok(t) = std::fs::read_to_string(pasta.join(arquivo)) else {
                        continue;
                    };
                    if t.len() <= MAX_VALOR {
                        i.gravar(secao, &t)?;
                        n += 1;
                    }
                }
            }
            definir_meta(i.conn()?, "legado_importado", "1")?;
            Ok(n)
        })
    }
}

// ---- SQL dos perfis --------------------------------------------------------------------------

fn meta_em(conn: &Connection, chave: &str) -> Resultado<Option<String>> {
    conn.query_row(
        "SELECT valor FROM meta WHERE chave = ?1",
        params![chave],
        |r| r.get(0),
    )
    .optional()
    .map_err(erro)
}

fn definir_meta(conn: &Connection, chave: &str, valor: &str) -> Resultado<()> {
    conn.execute(
        "INSERT INTO meta (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![chave, valor],
    )
    .map(|_| ())
    .map_err(erro)
}

fn perfis_em(conn: &Connection) -> Resultado<Vec<Perfil>> {
    let mut st = conn
        .prepare("SELECT id, nome, de_fabrica FROM perfis ORDER BY de_fabrica DESC, nome")
        .map_err(erro)?;
    st.query_map([], |r| {
        Ok(Perfil {
            id: r.get(0)?,
            nome: r.get(1)?,
            de_fabrica: r.get::<_, i64>(2)? == 1,
        })
    })
    .map_err(erro)?
    .collect::<Result<_, _>>()
    .map_err(erro)
}

fn perfil_em(conn: &Connection, id: i64) -> Resultado<Option<Perfil>> {
    Ok(perfis_em(conn)?.into_iter().find(|p| p.id == id))
}

fn fabrica_em(conn: &Connection) -> Resultado<Perfil> {
    perfis_em(conn)?
        .into_iter()
        .find(|p| p.de_fabrica)
        .ok_or_else(|| "banco de preferências: perfil de fábrica ausente".to_owned())
}

fn ativo_em(conn: &Connection) -> Resultado<Perfil> {
    let id = meta_em(conn, "perfil_ativo")?.and_then(|v| v.parse::<i64>().ok());
    match id.map(|i| perfil_em(conn, i)).transpose()?.flatten() {
        Some(p) => Ok(p),
        None => fabrica_em(conn),
    }
}

fn nome_valido(nome: &str) -> Resultado<String> {
    let n = nome.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err("Dê ao perfil um nome de 1 a 60 caracteres.".to_owned());
    }
    Ok(n.to_owned())
}

fn tabela_existe(conn: &Connection, nome: &str) -> Resultado<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        params![nome],
        |r| r.get(0),
    )
    .map_err(erro)
}

/// Apaga as preferências de um perfil (as linhas do `bancada-preferencias`).
fn apagar_linhas(conn: &Connection, perfil: i64) -> Resultado<()> {
    conn.execute(
        "DELETE FROM ui_preferencia WHERE app_id = ?1 AND perfil_id = ?2",
        params![APP_ID, perfil_id(perfil)],
    )
    .map(|_| ())
    .map_err(erro)
}

// ---- o perfil ativo no bancada-preferencias ----------------------------------------------------

impl Interno {
    fn conn(&mut self) -> Resultado<&Connection> {
        self.prefs
            .armazenamento_mut()
            .armazem_mut()
            .map(|a| a.conexao())
            .ok_or_else(|| erro("armazém fechado"))
    }

    fn escopo(&self) -> Escopo {
        let b = self.prefs.base();
        Escopo::app(&b.app_id, &b.perfil_id)
    }

    fn escopo_documento(&self, secao: &str) -> Escopo {
        let b = self.prefs.base();
        Escopo::documento(&b.app_id, &b.perfil_id, secao)
    }

    /// Valor guardado (`None` = ausente, vale o padrão).
    fn guardado<T: Serialize + DeserializeOwned>(
        &self,
        d: &Declaracao<T>,
        escopo: &Escopo,
    ) -> Option<T> {
        (self.prefs.preferencias().revisao(d, escopo) > 0).then(|| self.prefs.ler(d, escopo))
    }

    /// Grava se mudou; devolve se mudou.
    fn por<T: Serialize + DeserializeOwned + PartialEq>(
        &mut self,
        d: &Declaracao<T>,
        escopo: &Escopo,
        valor: &T,
    ) -> Resultado<bool> {
        if self.guardado(d, escopo).as_ref() == Some(valor) {
            return Ok(false);
        }
        self.prefs
            .gravar(d, escopo, valor)
            .map_err(|e| erro(format!("{e:?}")))?;
        Ok(true)
    }

    fn descarregar(&mut self) -> Resultado<()> {
        let r = bloquear(self.prefs.descarregar());
        if r.ok() {
            Ok(())
        } else {
            Err(erro(format!("{:?}", r.erro)))
        }
    }

    fn ler(&self, secao: &str) -> Option<String> {
        match forma(secao) {
            Forma::Mapa(d) => self.guardado(&d, &self.escopo()).map(|m| texto_de_mapa(&m)),
            Forma::Texto(d) => self.guardado(&d, &self.escopo()),
            Forma::Documento => self.guardado(&SECAO_EM_TEXTO, &self.escopo_documento(secao)),
            Forma::Casca => self.ler_casca(),
        }
    }

    /// O JSON da casca remontado dos campos (formato atual).
    fn ler_casca(&self) -> Option<String> {
        let escopo = self.escopo();
        let mapa = MapaDeLegado::casca();
        let mut obj = Map::new();
        for regra in &mapa.regras {
            if let Some(v) = self.guardado(&campo_da_casca(regra), &escopo) {
                obj.insert(regra.campo.to_owned(), v);
            }
        }
        if let Some(Value::Object(extras)) = self.guardado(&CASCA_EXTRAS, &escopo) {
            for (k, v) in extras {
                obj.entry(k).or_insert(v);
            }
        }
        if obj.is_empty() {
            return None;
        }
        // Campo recusado ou ausente vale o padrão da casca, sem derrubar os outros.
        let Ok(Value::Object(mut completo)) =
            serde_json::to_value(bancada_casca::Preferencias::default())
        else {
            return None;
        };
        completo.extend(obj);
        completo.insert("formato".to_owned(), Value::from(FORMATO_CASCA));
        serde_json::to_string(&Value::Object(completo)).ok()
    }

    /// Grava no perfil ativo (sem decidir perfil) e devolve se mudou algo.
    fn por_secao(&mut self, secao: &str, valor: &str) -> Resultado<bool> {
        match forma(secao) {
            Forma::Mapa(d) => {
                let escopo = self.escopo();
                self.por(&d, &escopo, &mapa_de_texto(valor))
            }
            Forma::Texto(d) => {
                let escopo = self.escopo();
                self.por(&d, &escopo, &valor.to_owned())
            }
            Forma::Documento => {
                let escopo = self.escopo_documento(secao);
                self.por(&SECAO_EM_TEXTO, &escopo, &valor.to_owned())
            }
            Forma::Casca => {
                let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(valor) else {
                    return Err(erro("preferências da janela não são um objeto JSON"));
                };
                self.por_casca(obj)
            }
        }
    }

    /// Campos do JSON da casca (formato atual) nos GUIDs da casca; o resto nos extras.
    fn por_casca(&mut self, mut obj: Map<String, Value>) -> Resultado<bool> {
        let escopo = self.escopo();
        let mapa = MapaDeLegado::casca();
        let mut mudou = false;
        for regra in &mapa.regras {
            if let Some(v) = obj.remove(regra.campo) {
                mudou |= self.por(&campo_da_casca(regra), &escopo, &v)?;
            }
        }
        obj.retain(|k, _| !campo_sem_guarda(&mapa, k));
        mudou |= self.por(&CASCA_EXTRAS, &escopo, &Value::Object(obj))?;
        Ok(mudou)
    }

    fn gravar(&mut self, secao: &str, valor: &str) -> Resultado<Gravacao> {
        if valor.len() > MAX_VALOR {
            return Err(format!("preferência \"{secao}\" grande demais"));
        }
        let ativo = ativo_em(self.conn()?)?;
        let mut resultado = Gravacao::NoAtivo;
        if ativo.de_fabrica {
            let existente = perfis_em(self.conn()?)?
                .into_iter()
                .find(|p| !p.de_fabrica && p.nome == NOME_PESSOAL);
            let pessoal = match existente {
                Some(p) => p,
                None => self.criar(NOME_PESSOAL, ativo.id)?,
            };
            // "Meu perfil" reusado parte do padrão, como o de fábrica de onde se partiu.
            apagar_linhas(self.conn()?, pessoal.id)?;
            self.ativar(pessoal.id)?;
            resultado = Gravacao::CriouPessoal;
        }
        let mudou = self.por_secao(secao, valor)?;
        self.descarregar()?;
        Ok(if mudou || resultado == Gravacao::CriouPessoal {
            resultado
        } else {
            Gravacao::SemMudanca
        })
    }

    fn ativar(&mut self, id: i64) -> Resultado<Perfil> {
        let p = perfil_em(self.conn()?, id)?.ok_or_else(|| format!("perfil {id} não existe"))?;
        bloquear(self.prefs.trocar_perfil(perfil_id(id)))
            .map_err(|r| erro(format!("não deu para trocar de perfil: {:?}", r.erro)))?;
        definir_meta(self.conn()?, "perfil_ativo", &id.to_string())?;
        Ok(p)
    }

    fn criar(&mut self, nome: &str, copiar_de: i64) -> Resultado<Perfil> {
        let nome = nome_valido(nome)?;
        self.descarregar()?;
        let conn = self.conn()?;
        if perfis_em(conn)?.iter().any(|p| p.nome == nome) {
            return Err(format!("Já existe um perfil chamado \"{nome}\"."));
        }
        conn.execute("INSERT INTO perfis (nome) VALUES (?1)", params![nome])
            .map_err(erro)?;
        let id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO ui_preferencia (app_id, perfil_id, escopo_tipo, escopo_id,
                 componente_guid, propriedade, versao_valor, valor_json, revisao, atualizado_em)
             SELECT app_id, ?1, escopo_tipo,
                 CASE WHEN escopo_id = perfil_id THEN ?1 ELSE escopo_id END,
                 componente_guid, propriedade, versao_valor, valor_json, 1, atualizado_em
             FROM ui_preferencia WHERE app_id = ?2 AND perfil_id = ?3",
            params![perfil_id(id), APP_ID, perfil_id(copiar_de)],
        )
        .map_err(erro)?;
        Ok(Perfil {
            id,
            nome,
            de_fabrica: false,
        })
    }

    fn apagar(&mut self, id: i64) -> Resultado<()> {
        let conn = self.conn()?;
        let p = perfil_em(conn, id)?.ok_or_else(|| format!("perfil {id} não existe"))?;
        if p.de_fabrica {
            return Err("O perfil de fábrica não pode ser apagado.".to_owned());
        }
        if ativo_em(conn)?.id == id {
            let f = fabrica_em(conn)?;
            self.ativar(f.id)?;
        }
        let conn = self.conn()?;
        conn.execute("DELETE FROM perfis WHERE id = ?1", params![id])
            .map_err(erro)?;
        apagar_linhas(conn, id)
    }

    fn maquina_escopo(&self) -> Escopo {
        let b = self.maquina.base();
        Escopo::dispositivo(&b.app_id, &b.perfil_id, DISPOSITIVO_LOCAL)
    }

    fn maquina_ler(&self, d: &Declaracao<Option<String>>) -> Option<String> {
        self.maquina.ler(d, &self.maquina_escopo())
    }

    fn maquina_gravar(&mut self, d: &Declaracao<Option<String>>, v: Option<&str>) -> Resultado<()> {
        let escopo = self.maquina_escopo();
        let v = v.map(str::to_owned);
        if self.maquina.ler(d, &escopo) == v {
            return Ok(());
        }
        self.maquina
            .gravar(d, &escopo, &v)
            .map_err(|e| erro(format!("{e:?}")))?;
        let r = bloquear(self.maquina.descarregar());
        if r.ok() {
            Ok(())
        } else {
            Err(erro(format!("{:?}", r.erro)))
        }
    }

    /// Migração de mão única das seções `chave=valor` (tabela `preferencias`) de todos os
    /// perfis. A tabela antiga fica como `preferencias_v1`; rodar de novo não faz nada.
    fn migrar_secoes_v1(&mut self) -> Resultado<()> {
        if !tabela_existe(self.conn()?, "preferencias")? {
            return Ok(());
        }
        let linhas: Vec<(i64, String, String)> = {
            let conn = self.conn()?;
            let mut st = conn
                .prepare("SELECT perfil, secao, valor FROM preferencias ORDER BY perfil, secao")
                .map_err(erro)?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(erro)?
                .collect::<Result<_, _>>()
                .map_err(erro)?
        };
        let ativo = ativo_em(self.conn()?)?;
        let mut por_perfil: BTreeMap<i64, Vec<(String, String)>> = BTreeMap::new();
        for (perfil, secao, valor) in linhas {
            por_perfil.entry(perfil).or_default().push((secao, valor));
        }
        for (perfil, secoes) in &por_perfil {
            bloquear(self.prefs.trocar_perfil(perfil_id(*perfil)))
                .map_err(|r| erro(format!("{:?}", r.erro)))?;
            for (secao, valor) in secoes {
                if secao == secoes::CASCA {
                    // O JSON do Bancada 1.x pelo mapa explícito da casca (densidade do 1.x
                    // convertida, marca e cópia do JSON original no próprio perfil).
                    let Ok(Value::Object(mut obj)) = serde_json::from_str::<Value>(valor) else {
                        continue;
                    };
                    let mapa = MapaDeLegado::casca();
                    bloquear(self.prefs.migrar_legado(&mapa, &Value::Object(obj.clone())))
                        .map_err(|e| erro(format!("{e:?}")))?;
                    for regra in &mapa.regras {
                        obj.remove(regra.campo);
                    }
                    obj.retain(|k, _| !campo_sem_guarda(&mapa, k));
                    let escopo = self.escopo();
                    self.por(&CASCA_EXTRAS, &escopo, &Value::Object(obj))?;
                } else {
                    self.por_secao(secao, valor)?;
                }
            }
            self.descarregar()?;
        }
        bloquear(self.prefs.trocar_perfil(perfil_id(ativo.id)))
            .map_err(|r| erro(format!("{:?}", r.erro)))?;
        let conn = self.conn()?;
        conn.execute_batch(&format!(
            "DROP TABLE IF EXISTS {TABELA_V1}; ALTER TABLE preferencias RENAME TO {TABELA_V1};"
        ))
        .map_err(erro)?;
        definir_meta(conn, "formato_preferencias", "2")?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn de_fabrica_existe_e_e_o_ativo_inicial_sem_preferencias() {
        let b = BancoPreferencias::em_memoria().expect("banco");
        let a = b.ativo().expect("ativo");
        assert!(a.de_fabrica);
        assert_eq!(a.nome, NOME_FABRICA);
        assert_eq!(b.ler(secoes::SOM).expect("ler"), None);
    }

    #[test]
    fn mudar_sobre_o_de_fabrica_cria_meu_perfil_e_o_de_fabrica_fica_intacto() {
        let b = BancoPreferencias::em_memoria().expect("banco");
        let fabrica = b.ativo().expect("ativo");
        assert_eq!(
            b.gravar(secoes::SOM, "volume=0.5\n").expect("gravar"),
            Gravacao::CriouPessoal
        );
        let ativo = b.ativo().expect("ativo");
        assert_eq!(ativo.nome, NOME_PESSOAL);
        assert_eq!(
            b.gravar(secoes::SOM, "volume=0.6\n").expect("gravar"),
            Gravacao::NoAtivo
        );
        assert_eq!(
            b.gravar(secoes::SOM, "volume=0.6\n").expect("gravar"),
            Gravacao::SemMudanca
        );
        b.ativar(fabrica.id).expect("ativar");
        assert_eq!(b.ler(secoes::SOM).expect("ler"), None, "fábrica = padrão");
        b.ativar(ativo.id).expect("ativar");
        assert_eq!(
            b.ler(secoes::SOM).expect("ler").as_deref(),
            Some("volume=0.6\n")
        );
    }

    #[test]
    fn criar_copia_renomear_e_apagar_sem_tocar_no_de_fabrica() {
        let b = BancoPreferencias::em_memoria().expect("banco");
        let fabrica = b.ativo().expect("ativo");
        b.gravar(secoes::TEMA, "noite").expect("gravar");
        let meu = b.ativo().expect("ativo");
        let aula = b.criar("Aula", meu.id).expect("criar");
        b.ativar(aula.id).expect("ativar");
        assert_eq!(b.ler(secoes::TEMA).expect("ler").as_deref(), Some("noite"));
        assert!(b.criar("Aula", meu.id).is_err(), "nome repetido");
        assert!(b.criar("   ", meu.id).is_err(), "nome vazio");
        b.renomear(aula.id, "Estudo").expect("renomear");
        assert!(b.renomear(fabrica.id, "X").is_err());
        assert!(b.apagar(fabrica.id).is_err());
        b.apagar(aula.id).expect("apagar");
        assert!(
            b.ativo().expect("ativo").de_fabrica,
            "apagar o ativo volta ao de fábrica"
        );
        let nomes: Vec<String> = b
            .perfis()
            .expect("perfis")
            .into_iter()
            .map(|p| p.nome)
            .collect();
        assert_eq!(
            nomes,
            vec![NOME_FABRICA.to_owned(), NOME_PESSOAL.to_owned()]
        );
    }

    #[test]
    fn importa_os_txt_antigos_uma_vez_e_persiste_no_arquivo() {
        let pasta = std::env::temp_dir().join(format!("pt-perfis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).expect("pasta");
        std::fs::write(pasta.join("preferencias.txt"), "volume=0.3\n").expect("txt");
        let caminho = pasta.join(ARQUIVO_BANCO);
        {
            let b = BancoPreferencias::abrir(&caminho).expect("banco");
            assert_eq!(b.importar_legado(&pasta).expect("importar"), 1);
            assert_eq!(
                b.importar_legado(&pasta).expect("importar"),
                0,
                "só uma vez"
            );
        }
        let b = BancoPreferencias::abrir(&caminho).expect("reabrir");
        assert_eq!(b.ativo().expect("ativo").nome, NOME_PESSOAL);
        assert_eq!(
            b.ler(secoes::SOM).expect("ler").as_deref(),
            Some("volume=0.3\n")
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn professor_fala_por_aula_vai_no_perfil_ativo_e_cada_perfil_tem_o_seu() {
        use crate::professor_por_aula::FalaPorAula;
        let b = BancoPreferencias::em_memoria().expect("banco");
        let secao = secoes::professor_fala("luciano.alves");
        assert_eq!(secao, "professor.fala.luciano.alves");
        assert_eq!(b.ler(&secao).expect("ler"), None, "padrão = nada escolhido");
        let mut f = FalaPorAula::default();
        f.definir("s03-a14", true);
        // Sobre o perfil de fábrica, grava em "Meu perfil", como toda preferência.
        assert_eq!(
            b.gravar(&secao, &f.para_texto()).expect("gravar"),
            Gravacao::CriouPessoal
        );
        let meu = b.ativo().expect("ativo");
        let lido = FalaPorAula::de_texto(&b.ler(&secao).expect("ler").expect("gravado"));
        assert_eq!(lido.escolhido("s03-a14"), Some(true));
        // Um perfil novo parte de uma cópia; mudar nele não mexe no outro.
        let outro = b.criar("Outro", meu.id).expect("criar");
        b.ativar(outro.id).expect("ativar");
        f.definir("s03-a14", false);
        b.gravar(&secao, &f.para_texto()).expect("gravar");
        b.ativar(meu.id).expect("ativar");
        let de_volta = FalaPorAula::de_texto(&b.ler(&secao).expect("ler").expect("gravado"));
        assert_eq!(de_volta.escolhido("s03-a14"), Some(true));
    }
    /// Banco no formato antigo (antes do `bancada-preferencias`): fábrica + 2 perfis com seções.
    fn banco_antigo(caminho: &Path) {
        let c = Connection::open(caminho).expect("abrir");
        c.execute_batch(SQL_V1).expect("esquema v1");
        c.execute_batch(
            "INSERT INTO perfis (id, nome, de_fabrica) VALUES (1, 'De fábrica', 1);
             INSERT INTO perfis (id, nome, de_fabrica) VALUES (2, 'Meu perfil', 0);
             INSERT INTO perfis (id, nome, de_fabrica) VALUES (3, 'Aula', 0);
             INSERT INTO meta (chave, valor) VALUES ('esquema', '1');
             INSERT INTO meta (chave, valor) VALUES ('legado_importado', '1');
             INSERT INTO meta (chave, valor) VALUES ('perfil_ativo', '3');",
        )
        .expect("perfis");
        let casca_1x = r#"{"tema":"noite","densidade":"confortavel","escala":1.25,
            "modo_ribbon":"recolhido","estilo_menu":"Errado","paineis_visiveis":{"teclado":true},"tela_cheia":true,
            "modo_foco":false,"ultima_rota":"inicio","menu_aberto":{"cursos":true}}"#;
        let linhas: &[(i64, &str, &str)] = &[
            (2, secoes::SOM, "timbre=0:0\nvolume=0.4\n"),
            (2, secoes::EXIBICAO, "rolagem=pagina\nseguir=1\n"),
            (2, secoes::TEMA, "grafite"),
            (2, secoes::CASCA, casca_1x),
            (2, "tela.teclado", "oitava=4\n"),
            (2, "aulas.vistas.luciano", "s01-a01=120\n"),
            (3, secoes::SOM, "volume=0.9\n"),
            (3, secoes::PARTITURA, "dedos=numeros\n"),
            (3, "professor.fala.luciano", "s03-a14=1\n"),
        ];
        for (perfil, secao, valor) in linhas {
            c.execute(
                "INSERT INTO preferencias (perfil, secao, valor) VALUES (?1, ?2, ?3)",
                params![perfil, secao, valor],
            )
            .expect("seção");
        }
    }

    #[test]
    fn migra_banco_antigo_com_varias_secoes_e_dois_perfis_uma_vez_so() {
        let pasta = tempfile::tempdir().expect("pasta");
        let caminho = pasta.path().join(ARQUIVO_BANCO);
        banco_antigo(&caminho);
        {
            let b = BancoPreferencias::abrir(&caminho).expect("abrir e migrar");
            let ativo = b.ativo().expect("ativo");
            assert_eq!(ativo.nome, "Aula", "o perfil ativo continua o mesmo");
            assert_eq!(
                b.ler(secoes::SOM).expect("ler").as_deref(),
                Some("volume=0.9\n")
            );
            assert_eq!(
                b.ler(secoes::PARTITURA).expect("ler").as_deref(),
                Some("dedos=numeros\n")
            );
            assert_eq!(
                b.ler("professor.fala.luciano").expect("ler").as_deref(),
                Some("s03-a14=1\n")
            );
            assert_eq!(
                b.ler(secoes::CASCA).expect("ler"),
                None,
                "Aula não tinha casca"
            );
            b.ativar(2).expect("ativar");
            let som = b.ler(secoes::SOM).expect("ler").expect("som");
            let p = crate::preferencias::PreferenciasSom::de_texto(&som);
            assert!((p.volume - 0.4).abs() < 1e-6);
            assert_eq!(
                b.ler(secoes::EXIBICAO).expect("ler").as_deref(),
                Some("rolagem=pagina\nseguir=1\n")
            );
            assert_eq!(
                b.ler(secoes::TEMA).expect("ler").as_deref(),
                Some("grafite")
            );
            assert_eq!(
                b.ler("tela.teclado").expect("ler").as_deref(),
                Some("oitava=4\n")
            );
            assert_eq!(
                b.ler("aulas.vistas.luciano").expect("ler").as_deref(),
                Some("s01-a01=120\n")
            );
            assert_eq!(
                b.ler("professor.fala.luciano").expect("ler"),
                None,
                "é do outro perfil"
            );
            // A casca do 1.x pelo MapaDeLegado: o "confortável" de lá é o Padrão do 2.0.
            let casca = b.ler(secoes::CASCA).expect("ler").expect("casca");
            let janela: bancada_casca::Preferencias =
                serde_json::from_str(&casca).expect("JSON da casca");
            assert_eq!(
                janela.tema, "grafite",
                "uma chave só de tema: a seção `tema` antiga vale também para a casca"
            );
            assert_eq!(janela.densidade, bancada_casca::Densidade::Padrao);
            assert!((janela.escala - 1.25).abs() < 1e-6);
            assert_eq!(janela.ultima_rota.as_deref(), Some("inicio"));
            assert_eq!(janela.paineis_visiveis.get("teclado"), Some(&true));
            assert!(!janela.tela_cheia, "tela cheia é efêmera, de propósito");
            assert_eq!(janela.modo_ribbon, bancada_casca::ModoRibbon::Recolhido);
            assert_eq!(janela.estilo_menu, None, "valor inválido vale o padrão");
        }
        let c = Connection::open(&caminho).expect("abrir cru");
        assert!(
            !tabela_existe(&c, "preferencias").expect("consulta"),
            "tabela antiga saiu"
        );
        let copia: i64 = c
            .query_row(&format!("SELECT COUNT(*) FROM {TABELA_V1}"), [], |r| {
                r.get(0)
            })
            .expect("cópia");
        assert_eq!(copia, 9, "a tabela antiga fica como cópia de segurança");
        assert_eq!(
            meta_em(&c, "formato_preferencias")
                .expect("meta")
                .as_deref(),
            Some("2")
        );
        drop(c);
        // Reabrir não migra de novo e mantém tudo.
        let b = BancoPreferencias::abrir(&caminho).expect("reabrir");
        assert_eq!(b.ativo().expect("ativo").nome, "Meu perfil");
        assert_eq!(
            b.ler(secoes::TEMA).expect("ler").as_deref(),
            Some("grafite")
        );
        b.gravar(secoes::TEMA, "noite").expect("gravar");
        drop(b);
        let b = BancoPreferencias::abrir(&caminho).expect("reabrir");
        assert_eq!(b.ler(secoes::TEMA).expect("ler").as_deref(), Some("noite"));
    }

    #[test]
    fn a_casca_do_2_0_vai_e_volta_inteira_por_perfil() {
        let b = BancoPreferencias::em_memoria().expect("banco");
        let p = bancada_casca::Preferencias {
            tema: "bancada-escuro".to_owned(),
            densidade: bancada_casca::Densidade::Confortavel,
            escala: 1.1,
            largura_menu: Some(260.0),
            ..Default::default()
        };
        let json = serde_json::to_string(&p).expect("json");
        assert_eq!(
            b.gravar(secoes::CASCA, &json).expect("gravar"),
            Gravacao::CriouPessoal
        );
        assert_eq!(
            b.gravar(secoes::CASCA, &json).expect("gravar"),
            Gravacao::SemMudanca
        );
        let lido: bancada_casca::Preferencias =
            serde_json::from_str(&b.ler(secoes::CASCA).expect("ler").expect("casca"))
                .expect("json");
        assert_eq!(lido, p, "Confortável do 2.0 não vira Padrão; extras voltam");
        let fabrica = b.perfis().expect("perfis")[0].id;
        b.ativar(fabrica).expect("ativar");
        assert_eq!(b.ler(secoes::CASCA).expect("ler"), None);
    }

    #[test]
    fn porta_midi_e_soundfont_sao_da_maquina_e_nao_do_perfil() {
        let pasta = tempfile::tempdir().expect("pasta");
        let caminho = pasta.path().join(ARQUIVO_BANCO);
        {
            let b = BancoPreferencias::abrir(&caminho).expect("banco");
            assert_eq!(b.porta_midi(), None);
            b.definir_porta_midi(Some("Casio USB-MIDI")).expect("porta");
            b.definir_soundfont(Some("/sf2/piano.sf2")).expect("sf2");
            b.gravar(secoes::TEMA, "noite").expect("gravar");
            let fabrica = b.perfis().expect("perfis")[0].id;
            b.ativar(fabrica).expect("ativar");
            assert_eq!(b.porta_midi().as_deref(), Some("Casio USB-MIDI"));
        }
        let b = BancoPreferencias::abrir(&caminho).expect("reabrir");
        assert_eq!(b.porta_midi().as_deref(), Some("Casio USB-MIDI"));
        assert_eq!(b.soundfont().as_deref(), Some("/sf2/piano.sf2"));
        b.definir_soundfont(None).expect("esquecer");
        assert_eq!(b.soundfont(), None);
    }
}
