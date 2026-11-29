//! A **Árvore do Curso** (CONTEXT.md): a navegação do Curso escolhido no menu lateral, sem janela.
//!
//! - Curso de tutor: Seção › Aula › Exercício, filhos do item "Cursos" (4 níveis de
//!   [`ItemNavegacao`] com ele, cada um com rota);
//! - Curso de fábrica: Lição › Exercício.
//!
//! Tudo aqui é lógica pura e testável: as rotas (e o caminho de volta, [`DestinoCurso::de_rota`]),
//! a montagem do item "Cursos", as contagens do que falta, a trilha e a escolha automática da
//! tela da Aula pelo conteúdo ([`escolher_tela`]). O desenho fica em `tela_cursos` e a ligação
//! com a casca, em `app`.
//!
//! # Rotas
//!
//! Todas começam por `cursos` (a rota da Ficha do Curso), então a casca acende o item mais
//! específico por prefixo e lembra o aberto e o fechado pela mesma chave:
//!
//! | Destino | Rota |
//! |---|---|
//! | Ficha do Curso | `cursos` |
//! | Seção | `cursos:<curso>:<seção>` |
//! | Aula | `cursos:<curso>:<seção>:<lição>` |
//! | Exercício | `cursos:<curso>:<seção>:<lição>:<exercício>` |
//! | Lição de fábrica | `cursos:fabrica:<lição>` |
//! | Exercício de fábrica | `cursos:fabrica:<lição>:<exercício>` |
//!
//! Contagens: só a Aula (e a Lição de fábrica) leva `.contagem(n)` com os Exercícios que faltam. A
//! Seção não leva a própria: o menu mostra a soma dos filhos quando ela está fechada, e a soma do
//! item "Cursos" fechado não conta nada duas vezes (regra do README da casca).

use crate::aula_vista::{AulasVistas, rotulo_com_marca, secao_vista};
use crate::cursos::{CursoListado, ID_FABRICA, LicaoNaArvore, ProgressoCurso, SecaoNaArvore, Selo};
use crate::estado::{ROTA_CURSOS, ROTA_EXERCICIOS};
use crate::exercicios::EstadoExercicios;
use bancada_casca::ItemNavegacao;

/// Rota da Ficha do Curso e prefixo de todas as outras.
pub const ROTA_FICHA: &str = "cursos";

/// Id do topo do item Cursos (o seletor de Curso), desenhado pela casca acima da árvore.
pub const ID_TOPO_SELETOR: &str = "cursos.seletor";

/// O selo discreto dos Exercícios não revisados: símbolo e texto, nunca só cor.
pub const SELO_NAO_REVISADO: &str = "[!] não revisado";

/// Marca do Exercício concluído, no começo do rótulo. Texto simples, como no resto do app: a
/// fonte da janela não tem o glifo ✓ (o teste `a_fonte_da_janela_tem_os_simbolos_dos_cursos`
/// confere), e símbolo sozinho nunca basta.
pub const MARCA_CONCLUIDO: &str = "[OK]";

// --- Rotas ------------------------------------------------------------------------------------

/// Para onde uma rota `cursos…` leva.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DestinoCurso {
    /// A Ficha do Curso escolhido.
    Ficha,
    Secao {
        curso: String,
        secao: String,
    },
    /// Aula de um Curso de tutor (`secao` presente) ou Lição de fábrica (`secao` ausente).
    Aula {
        curso: String,
        secao: Option<String>,
        licao: String,
    },
    Exercicio {
        curso: String,
        secao: Option<String>,
        licao: String,
        exercicio: String,
    },
}

/// Troca `%`, `:` e `/` por `%XX`, para o id caber num segmento da rota.
fn escapar(s: &str) -> String {
    let mut saida = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '%' => saida.push_str("%25"),
            ':' => saida.push_str("%3A"),
            '/' => saida.push_str("%2F"),
            outro => saida.push(outro),
        }
    }
    saida
}

fn desescapar(s: &str) -> String {
    s.replace("%3A", ":")
        .replace("%2F", "/")
        .replace("%25", "%")
}

impl DestinoCurso {
    /// A rota deste destino.
    pub fn rota(&self) -> String {
        let mut partes = vec![ROTA_FICHA.to_owned()];
        match self {
            Self::Ficha => {}
            Self::Secao { curso, secao } => {
                partes.extend([escapar(curso), escapar(secao)]);
            }
            Self::Aula {
                curso,
                secao,
                licao,
            } => {
                partes.push(escapar(curso));
                partes.extend(secao.iter().map(|s| escapar(s)));
                partes.push(escapar(licao));
            }
            Self::Exercicio {
                curso,
                secao,
                licao,
                exercicio,
            } => {
                partes.push(escapar(curso));
                partes.extend(secao.iter().map(|s| escapar(s)));
                partes.extend([escapar(licao), escapar(exercicio)]);
            }
        }
        partes.join(":")
    }

    /// O destino de uma rota; `None` se ela não é de Curso ou está malformada.
    pub fn de_rota(texto: &str) -> Option<Self> {
        if texto == ROTA_FICHA {
            return Some(Self::Ficha);
        }
        let resto = texto.strip_prefix(ROTA_FICHA)?.strip_prefix(':')?;
        let partes: Vec<String> = resto.split(':').map(desescapar).collect();
        if partes.iter().any(String::is_empty) {
            return None;
        }
        let fabrica = partes.first().is_some_and(|c| c == ID_FABRICA);
        match (fabrica, partes.as_slice()) {
            (true, [curso, licao]) => Some(Self::Aula {
                curso: curso.clone(),
                secao: None,
                licao: licao.clone(),
            }),
            (true, [curso, licao, exercicio]) => Some(Self::Exercicio {
                curso: curso.clone(),
                secao: None,
                licao: licao.clone(),
                exercicio: exercicio.clone(),
            }),
            (false, [curso, secao]) => Some(Self::Secao {
                curso: curso.clone(),
                secao: secao.clone(),
            }),
            (false, [curso, secao, licao]) => Some(Self::Aula {
                curso: curso.clone(),
                secao: Some(secao.clone()),
                licao: licao.clone(),
            }),
            (false, [curso, secao, licao, exercicio]) => Some(Self::Exercicio {
                curso: curso.clone(),
                secao: Some(secao.clone()),
                licao: licao.clone(),
                exercicio: exercicio.clone(),
            }),
            _ => None,
        }
    }

    /// O Curso a que o destino pertence (`None` na Ficha, que vale para o Curso escolhido).
    pub fn curso(&self) -> Option<&str> {
        match self {
            Self::Ficha => None,
            Self::Secao { curso, .. }
            | Self::Aula { curso, .. }
            | Self::Exercicio { curso, .. } => Some(curso),
        }
    }

    /// A Aula (ou Lição) do destino, se ele chega a uma.
    pub fn licao(&self) -> Option<&str> {
        match self {
            Self::Aula { licao, .. } | Self::Exercicio { licao, .. } => Some(licao),
            _ => None,
        }
    }

    pub fn exercicio(&self) -> Option<&str> {
        match self {
            Self::Exercicio { exercicio, .. } => Some(exercicio),
            _ => None,
        }
    }

    /// O destino que o app lembra para a próxima abertura: Ficha e Seção valem como são; Aula e
    /// Exercício voltam à Seção (Lição de fábrica, à Ficha), para o app não abrir um vídeo
    /// sozinho ao ser aberto.
    pub fn para_lembrar(&self) -> Self {
        match self {
            Self::Aula {
                curso,
                secao: Some(secao),
                ..
            }
            | Self::Exercicio {
                curso,
                secao: Some(secao),
                ..
            } => Self::Secao {
                curso: curso.clone(),
                secao: secao.clone(),
            },
            Self::Aula { secao: None, .. } | Self::Exercicio { secao: None, .. } => Self::Ficha,
            outro => outro.clone(),
        }
    }
}

/// `true` se a rota é a Ficha ou uma rota de dentro de um Curso.
pub fn e_rota_de_curso(texto: &str) -> bool {
    texto == ROTA_FICHA
        || texto
            .strip_prefix(ROTA_FICHA)
            .is_some_and(|r| r.starts_with(':'))
}

/// A tela do app que desenha a rota: `exercicios` para os destinos do Curso de fábrica (que
/// usam a tela guiada de Exercícios), `cursos` para o resto de dentro de um Curso; qualquer outra
/// rota é a própria tela.
pub fn tela_da_rota(texto: &str) -> &str {
    if !e_rota_de_curso(texto) {
        return texto;
    }
    match DestinoCurso::de_rota(texto) {
        Some(DestinoCurso::Aula { curso, .. } | DestinoCurso::Exercicio { curso, .. })
            if curso == ID_FABRICA =>
        {
            ROTA_EXERCICIOS
        }
        _ => ROTA_CURSOS,
    }
}

// --- Escolha da tela da Aula ------------------------------------------------------------------

/// Que tela o componente da Aula mostra, escolhida pelo conteúdo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelaDaAula {
    /// Aula só com vídeo.
    Video,
    /// Aula com vídeo e Exercício: vídeo, partitura e teclado (o Player de Aula).
    Player,
    /// Exercício sem vídeo: partitura e teclado.
    PartituraETeclado,
    /// Exercício do Curso de fábrica: a tela guiada de Exercícios, com o teclado.
    Fabrica,
    /// Nem vídeo nem Exercício para mostrar.
    Vazia,
}

/// Escolhe a tela pelo conteúdo: `tem_video` é a Aula ter o vídeo do tutor (`aula` no Curso) e
/// `exercicios` quantos Exercícios o aluno pode abrir agora.
pub fn escolher_tela(curso_de_fabrica: bool, tem_video: bool, exercicios: usize) -> TelaDaAula {
    match (curso_de_fabrica, tem_video, exercicios) {
        (true, _, _) => TelaDaAula::Fabrica,
        (false, true, 0) => TelaDaAula::Video,
        (false, true, _) => TelaDaAula::Player,
        (false, false, 0) => TelaDaAula::Vazia,
        (false, false, _) => TelaDaAula::PartituraETeclado,
    }
}

/// A tela que de fato aparece: sem o vídeo aberto (arquivo não achado, pasta não indicada), a
/// Aula cai para o que ainda dá para mostrar.
pub fn tela_efetiva(tela: TelaDaAula, exercicios: usize, player_aberto: bool) -> TelaDaAula {
    match tela {
        TelaDaAula::Video | TelaDaAula::Player if player_aberto => tela,
        TelaDaAula::Video | TelaDaAula::Player if exercicios > 0 => TelaDaAula::PartituraETeclado,
        TelaDaAula::Video | TelaDaAula::Player => TelaDaAula::Vazia,
        outra => outra,
    }
}

/// A Aula tem o vídeo do próprio tutor.
pub fn tem_video_do_tutor(l: &LicaoNaArvore) -> bool {
    l.aula.is_some()
}

// --- Montagem do grupo ------------------------------------------------------------------------

fn rotulo_do_exercicio(titulo: &str, concluido: bool, nao_revisado: bool) -> String {
    let mut r = String::new();
    if concluido {
        r.push_str(MARCA_CONCLUIDO);
        r.push(' ');
    }
    r.push_str(titulo);
    if nao_revisado {
        r.push_str(" · ");
        r.push_str(SELO_NAO_REVISADO);
    }
    r
}

fn item(destino: &DestinoCurso, rotulo: String, icone: &str) -> ItemNavegacao {
    let rota = destino.rota();
    ItemNavegacao::novo(rota.clone(), rotulo, icone).id(rota)
}

/// Quantos Exercícios visíveis da Aula ainda faltam concluir.
pub fn faltam_na_aula(
    l: &LicaoNaArvore,
    progresso: &ProgressoCurso,
    permitir_nao_revisado: bool,
) -> usize {
    l.visiveis(permitir_nao_revisado)
        .filter(|x| !progresso.concluido(&x.id))
        .count()
}

fn item_da_aula(
    curso: &str,
    secao: &str,
    l: &LicaoNaArvore,
    progresso: &ProgressoCurso,
    permitir: bool,
    vistas: &AulasVistas,
) -> ItemNavegacao {
    let destino = DestinoCurso::Aula {
        curso: curso.to_owned(),
        secao: Some(secao.to_owned()),
        licao: l.id.clone(),
    };
    let filhos: Vec<ItemNavegacao> = l
        .visiveis(permitir)
        .map(|x| {
            item(
                &DestinoCurso::Exercicio {
                    curso: curso.to_owned(),
                    secao: Some(secao.to_owned()),
                    licao: l.id.clone(),
                    exercicio: x.id.clone(),
                },
                rotulo_do_exercicio(&x.titulo, progresso.concluido(&x.id), x.nao_revisado()),
                "nota",
            )
        })
        .collect();
    let faltam = faltam_na_aula(l, progresso, permitir);
    let mut aula = item(
        &destino,
        rotulo_com_marca(
            format!("Aula {}: {}", l.numero, l.titulo),
            vistas.aula_vista(&l.id, faltam),
        ),
        "tocar",
    );
    if faltam > 0 {
        aula = aula.contagem(faltam as u64);
    }
    aula.filhos(filhos)
}

fn item_da_secao(
    curso: &str,
    s: &SecaoNaArvore,
    progresso: &ProgressoCurso,
    permitir: bool,
    vistas: &AulasVistas,
) -> ItemNavegacao {
    let destino = DestinoCurso::Secao {
        curso: curso.to_owned(),
        secao: s.id.clone(),
    };
    let vista = secao_vista(
        s.licoes
            .iter()
            .map(|l| vistas.aula_vista(&l.id, faltam_na_aula(l, progresso, permitir))),
    );
    item(
        &destino,
        rotulo_com_marca(format!("Seção {}: {}", s.numero, s.titulo), vista),
        "abrir",
    )
    .filhos(
        s.licoes
            .iter()
            .map(|l| item_da_aula(curso, &s.id, l, progresso, permitir, vistas))
            .collect(),
    )
}

fn itens_da_fabrica(f: &EstadoExercicios) -> Vec<ItemNavegacao> {
    f.licoes
        .iter()
        .enumerate()
        .map(|(li, licao)| {
            let faixa = f.faixas.get(li).cloned().unwrap_or(0..0);
            let (feitos, total) = f.andamento_licao(li);
            let filhos: Vec<ItemNavegacao> = faixa
                .map(|xi| {
                    let x = &f.exercicios[xi];
                    let destino = DestinoCurso::Exercicio {
                        curso: ID_FABRICA.to_owned(),
                        secao: None,
                        licao: licao.id.clone(),
                        exercicio: x.id.clone(),
                    };
                    let it = item(
                        &destino,
                        rotulo_do_exercicio(&x.titulo, f.concluido(xi), false),
                        "nota",
                    );
                    match f.motivo_bloqueio(xi) {
                        Some(motivo) => it.indisponivel("bloqueado", motivo),
                        None => it,
                    }
                })
                .collect();
            let destino = DestinoCurso::Aula {
                curso: ID_FABRICA.to_owned(),
                secao: None,
                licao: licao.id.clone(),
            };
            let mut it = item(&destino, licao.titulo.clone(), "tocar");
            if total > feitos {
                it = it.contagem((total - feitos) as u64);
            }
            it.filhos(filhos)
        })
        .collect()
}

/// A partir de quantos Cursos instalados o seletor ganha a caixa de pesquisa.
pub const CURSOS_PARA_PESQUISA: usize = 4;

/// O seletor de Curso mostra a pesquisa quando há vários Cursos.
#[must_use]
pub fn seletor_tem_pesquisa(quantidade: usize) -> bool {
    quantidade >= CURSOS_PARA_PESQUISA
}

/// O Curso aparece na lista filtrada se cada palavra da pesquisa está no nome ou no autor,
/// sem diferenciar maiúsculas nem acentos.
#[must_use]
pub fn curso_casa_com_pesquisa(nome: &str, autor: &str, pesquisa: &str) -> bool {
    let normal = |t: &str| -> String {
        t.chars()
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                outro => outro,
            })
            .collect()
    };
    let alvo = format!("{} {}", normal(nome), normal(autor));
    normal(pesquisa)
        .split_whitespace()
        .all(|palavra| alvo.contains(palavra))
}

/// O item "Cursos" do primeiro nível do menu lateral: toca na Ficha do Curso, leva o seletor de
/// Curso no topo e tem por filhos a Árvore do Curso escolhido.
pub fn item_cursos(
    curso: &CursoListado,
    progresso: &ProgressoCurso,
    permitir_nao_revisado: bool,
    fabrica: &EstadoExercicios,
    vistas: &AulasVistas,
) -> ItemNavegacao {
    let filhos = if curso.e_fabrica() {
        itens_da_fabrica(fabrica)
    } else {
        curso
            .arvore
            .iter()
            .map(|s| item_da_secao(&curso.id, s, progresso, permitir_nao_revisado, vistas))
            .collect()
    };
    ItemNavegacao::novo(ROTA_FICHA, "Cursos", "exercicios")
        .id(ROTA_FICHA)
        .com_topo(ID_TOPO_SELETOR)
        .filhos(filhos)
}

// --- Trilha -----------------------------------------------------------------------------------

/// Um elo da trilha, sem tipo da casca: rótulo e, se for link, a rota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EloDaTrilha {
    pub rotulo: String,
    pub rota: Option<String>,
}

/// A trilha de um destino: Curso › Seção › Aula › Exercício (Curso › Lição › Exercício na
/// fábrica). Todo elo é link, menos o último. `curso` é o Curso do destino, se conhecido.
pub fn trilha(
    curso: Option<&CursoListado>,
    fabrica: &EstadoExercicios,
    destino: &DestinoCurso,
) -> Vec<EloDaTrilha> {
    let mut elos = Vec::new();
    let titulo_do_curso = match (curso, destino.curso()) {
        (Some(c), _) => c.titulo.clone(),
        (None, Some(id)) if id == ID_FABRICA => "Curso de fábrica".to_owned(),
        (None, Some(id)) => id.to_owned(),
        (None, None) => "Curso".to_owned(),
    };
    elos.push(EloDaTrilha {
        rotulo: titulo_do_curso,
        rota: Some(ROTA_FICHA.to_owned()),
    });
    match destino {
        DestinoCurso::Ficha => {}
        DestinoCurso::Secao { secao, .. } => {
            elos.push(elo_da_secao(curso, secao, None));
        }
        DestinoCurso::Aula {
            curso: c,
            secao,
            licao,
        } => {
            if let Some(s) = secao {
                elos.push(elo_da_secao(
                    curso,
                    s,
                    Some(DestinoCurso::Secao {
                        curso: c.clone(),
                        secao: s.clone(),
                    }),
                ));
            }
            elos.push(elo_da_aula(curso, fabrica, secao.as_deref(), licao, None));
        }
        DestinoCurso::Exercicio {
            curso: c,
            secao,
            licao,
            exercicio,
        } => {
            if let Some(s) = secao {
                elos.push(elo_da_secao(
                    curso,
                    s,
                    Some(DestinoCurso::Secao {
                        curso: c.clone(),
                        secao: s.clone(),
                    }),
                ));
            }
            let da_aula = DestinoCurso::Aula {
                curso: c.clone(),
                secao: secao.clone(),
                licao: licao.clone(),
            };
            elos.push(elo_da_aula(
                curso,
                fabrica,
                secao.as_deref(),
                licao,
                Some(da_aula),
            ));
            elos.push(EloDaTrilha {
                rotulo: titulo_do_exercicio(curso, fabrica, licao, exercicio),
                rota: None,
            });
        }
    }
    // O último elo é a página atual: texto, não link.
    if let Some(ultimo) = elos.last_mut() {
        ultimo.rota = None;
    }
    elos
}

fn elo_da_secao(
    curso: Option<&CursoListado>,
    secao: &str,
    para: Option<DestinoCurso>,
) -> EloDaTrilha {
    let rotulo = curso
        .and_then(|c| c.arvore.iter().find(|s| s.id == secao))
        .map_or_else(
            || secao.to_owned(),
            |s| format!("Seção {}: {}", s.numero, s.titulo),
        );
    EloDaTrilha {
        rotulo,
        rota: para.map(|d| d.rota()),
    }
}

fn elo_da_aula(
    curso: Option<&CursoListado>,
    fabrica: &EstadoExercicios,
    secao: Option<&str>,
    licao: &str,
    para: Option<DestinoCurso>,
) -> EloDaTrilha {
    let rotulo = match (secao, curso) {
        (Some(s), Some(c)) => c
            .arvore
            .iter()
            .find(|x| x.id == s)
            .and_then(|x| x.licoes.iter().find(|l| l.id == licao))
            .map(|l| format!("Aula {}: {}", l.numero, l.titulo)),
        (None, _) => fabrica
            .licoes
            .iter()
            .find(|l| l.id == licao)
            .map(|l| l.titulo.clone()),
        _ => None,
    };
    EloDaTrilha {
        rotulo: rotulo.unwrap_or_else(|| licao.to_owned()),
        rota: para.map(|d| d.rota()),
    }
}

fn titulo_do_exercicio(
    curso: Option<&CursoListado>,
    fabrica: &EstadoExercicios,
    licao: &str,
    exercicio: &str,
) -> String {
    let de_tutor = curso.filter(|c| !c.e_fabrica()).and_then(|c| {
        c.arvore
            .iter()
            .flat_map(|s| &s.licoes)
            .find(|l| l.id == licao)
            .and_then(|l| l.exercicios.iter().find(|x| x.id == exercicio))
            .map(|x| x.titulo.clone())
    });
    de_tutor
        .or_else(|| {
            fabrica
                .exercicios
                .iter()
                .find(|x| x.id == exercicio)
                .map(|x| x.titulo.clone())
        })
        .unwrap_or_else(|| exercicio.to_owned())
}

// --- Busca ------------------------------------------------------------------------------------

/// A Aula `licao` do Curso de tutor.
pub fn achar_licao<'a>(curso: &'a CursoListado, licao: &str) -> Option<&'a LicaoNaArvore> {
    curso
        .arvore
        .iter()
        .flat_map(|s| &s.licoes)
        .find(|l| l.id == licao)
}

/// O destino existe no Curso (ou na fábrica)? Serve para vetar uma rota lembrada que sumiu.
pub fn destino_existe(
    cursos: &[CursoListado],
    fabrica: &EstadoExercicios,
    destino: &DestinoCurso,
) -> bool {
    let Some(id) = destino.curso() else {
        return true;
    };
    let Some(curso) = cursos.iter().find(|c| c.id == id) else {
        return false;
    };
    if curso.e_fabrica() {
        return match destino {
            DestinoCurso::Aula { licao, .. } => fabrica.posicao_licao(licao).is_some(),
            DestinoCurso::Exercicio {
                licao, exercicio, ..
            } => fabrica.posicao(exercicio).is_some_and(|i| {
                fabrica
                    .licoes
                    .get(fabrica.exercicios[i].licao)
                    .is_some_and(|l| l.id == *licao)
            }),
            _ => false,
        };
    }
    match destino {
        DestinoCurso::Ficha => true,
        DestinoCurso::Secao { secao, .. } => curso.arvore.iter().any(|s| s.id == *secao),
        DestinoCurso::Aula { secao, licao, .. } => {
            achar_licao_na_secao(curso, secao.as_deref(), licao).is_some()
        }
        DestinoCurso::Exercicio {
            secao,
            licao,
            exercicio,
            ..
        } => achar_licao_na_secao(curso, secao.as_deref(), licao)
            .is_some_and(|l| l.exercicios.iter().any(|x| x.id == *exercicio)),
    }
}

fn achar_licao_na_secao<'a>(
    curso: &'a CursoListado,
    secao: Option<&str>,
    licao: &str,
) -> Option<&'a LicaoNaArvore> {
    curso
        .arvore
        .iter()
        .filter(|s| secao.is_none_or(|id| s.id == id))
        .flat_map(|s| &s.licoes)
        .find(|l| l.id == licao)
}

/// Texto do selo do Curso para o seletor (símbolo e rótulo, nunca só cor).
pub fn texto_do_curso_no_seletor(c: &CursoListado) -> String {
    let selo: Selo = c.selo;
    format!("{} · {} {}", c.titulo, selo.simbolo(), selo.rotulo())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cursos::apoio_testes::{ID_CURSO, instalar_sintetico};
    use crate::cursos::listar_cursos;
    use crate::exercicios::EstadoExercicios;

    fn curso_sintetico() -> (tempfile::TempDir, CursoListado) {
        let dados = tempfile::tempdir().expect("dados");
        instalar_sintetico(dados.path(), None);
        let (mut lista, _) = listar_cursos(Some(dados.path()));
        let curso = lista.remove(1);
        (dados, curso)
    }

    fn fabrica() -> EstadoExercicios {
        EstadoExercicios::novo(None)
    }

    fn rotulos(it: &[ItemNavegacao]) -> Vec<&str> {
        it.iter().map(|i| i.rotulo.as_str()).collect()
    }

    // --- rotas ---

    #[test]
    fn rotas_ida_e_volta() {
        let casos = [
            DestinoCurso::Ficha,
            DestinoCurso::Secao {
                curso: "teste.sintetico".into(),
                secao: "s03".into(),
            },
            DestinoCurso::Aula {
                curso: "teste.sintetico".into(),
                secao: Some("s03".into()),
                licao: "s03-a14".into(),
            },
            DestinoCurso::Exercicio {
                curso: "teste.sintetico".into(),
                secao: Some("s03".into()),
                licao: "s03-a14".into(),
                exercicio: "cinco-notas".into(),
            },
            DestinoCurso::Aula {
                curso: ID_FABRICA.into(),
                secao: None,
                licao: "primeiros-passos".into(),
            },
            DestinoCurso::Exercicio {
                curso: ID_FABRICA.into(),
                secao: None,
                licao: "primeiros-passos".into(),
                exercicio: "primeiros-passos/3".into(),
            },
        ];
        for d in casos {
            let rota = d.rota();
            assert!(rota.starts_with(ROTA_FICHA), "{rota}");
            assert_eq!(DestinoCurso::de_rota(&rota), Some(d.clone()), "{rota}");
        }
    }

    #[test]
    fn rotas_tem_forma_estavel() {
        assert_eq!(DestinoCurso::Ficha.rota(), "cursos");
        assert_eq!(
            DestinoCurso::Exercicio {
                curso: "c".into(),
                secao: Some("s".into()),
                licao: "l".into(),
                exercicio: "x".into()
            }
            .rota(),
            "cursos:c:s:l:x"
        );
        // O id da fábrica traz "/": vai escapado, sem quebrar o segmento.
        assert_eq!(
            DestinoCurso::Exercicio {
                curso: ID_FABRICA.into(),
                secao: None,
                licao: "l".into(),
                exercicio: "l/3".into()
            }
            .rota(),
            "cursos:fabrica:l:l%2F3"
        );
    }

    #[test]
    fn rota_malformada_ou_de_outra_area_nao_e_destino() {
        for r in [
            "",
            "inicio",
            "cursos:",
            "cursos::s",
            "cursos:c",
            "cursos:c:s:l:x:y",
            "cursosx",
            "cursosx:a:b",
            "cursos:fabrica",
            "cursos:fabrica:a:b:c",
        ] {
            assert_eq!(DestinoCurso::de_rota(r), None, "{r:?}");
        }
        assert!(e_rota_de_curso("cursos"));
        assert!(e_rota_de_curso("cursos:c:s"));
        assert!(!e_rota_de_curso("cursosx"));
        assert!(!e_rota_de_curso("exercicios"));
    }

    #[test]
    fn so_ficha_e_secao_sao_lembradas() {
        let aula = DestinoCurso::Aula {
            curso: "c".into(),
            secao: Some("s".into()),
            licao: "l".into(),
        };
        assert_eq!(
            aula.para_lembrar(),
            DestinoCurso::Secao {
                curso: "c".into(),
                secao: "s".into()
            }
        );
        let fab = DestinoCurso::Exercicio {
            curso: ID_FABRICA.into(),
            secao: None,
            licao: "l".into(),
            exercicio: "l/1".into(),
        };
        assert_eq!(fab.para_lembrar(), DestinoCurso::Ficha);
        assert_eq!(DestinoCurso::Ficha.para_lembrar(), DestinoCurso::Ficha);
    }

    #[test]
    fn a_tela_da_rota_manda_a_fabrica_para_exercicios_e_o_resto_para_cursos() {
        assert_eq!(tela_da_rota("cursos"), ROTA_CURSOS);
        assert_eq!(tela_da_rota("cursos:c:s"), ROTA_CURSOS);
        assert_eq!(tela_da_rota("cursos:c:s:l:x"), ROTA_CURSOS);
        assert_eq!(tela_da_rota("cursos:fabrica:l"), ROTA_EXERCICIOS);
        assert_eq!(tela_da_rota("cursos:fabrica:l:l%2F1"), ROTA_EXERCICIOS);
        assert_eq!(tela_da_rota("cursos:malformada::"), ROTA_CURSOS);
        assert_eq!(tela_da_rota("partitura"), "partitura");
        assert_eq!(tela_da_rota("exercicios"), "exercicios");
    }

    // --- escolha da tela ---

    #[test]
    fn a_tela_da_aula_sai_do_conteudo() {
        assert_eq!(escolher_tela(false, true, 0), TelaDaAula::Video);
        assert_eq!(escolher_tela(false, true, 1), TelaDaAula::Player);
        assert_eq!(escolher_tela(false, true, 5), TelaDaAula::Player);
        assert_eq!(
            escolher_tela(false, false, 2),
            TelaDaAula::PartituraETeclado
        );
        assert_eq!(escolher_tela(false, false, 0), TelaDaAula::Vazia);
        // A fábrica tem a tela guiada, com ou sem "vídeo".
        assert_eq!(escolher_tela(true, false, 3), TelaDaAula::Fabrica);
    }

    #[test]
    fn sem_o_video_aberto_a_aula_cai_para_o_que_da_para_mostrar() {
        use TelaDaAula::*;
        assert_eq!(tela_efetiva(Player, 2, true), Player);
        assert_eq!(tela_efetiva(Video, 0, true), Video);
        assert_eq!(tela_efetiva(Player, 2, false), PartituraETeclado);
        assert_eq!(tela_efetiva(Video, 0, false), Vazia);
        assert_eq!(tela_efetiva(PartituraETeclado, 1, false), PartituraETeclado);
        assert_eq!(tela_efetiva(Fabrica, 3, false), Fabrica);
    }

    #[test]
    fn a_tela_vem_do_manifesto_sintetico() {
        let (_d, c) = curso_sintetico();
        let a12 = achar_licao(&c, "s03-a12").expect("assistir");
        let a14 = achar_licao(&c, "s03-a14").expect("exercicios");
        assert!(tem_video_do_tutor(a12) && tem_video_do_tutor(a14));
        assert_eq!(
            escolher_tela(false, tem_video_do_tutor(a12), a12.visiveis(true).count()),
            TelaDaAula::Video
        );
        assert_eq!(
            escolher_tela(false, tem_video_do_tutor(a14), a14.visiveis(true).count()),
            TelaDaAula::Player
        );
    }

    /// O item dentro de um grupo, como o menu o recebe (a validação da casca é por grupo).
    fn no_menu(item: ItemNavegacao) -> bancada_casca::GrupoNavegacao {
        bancada_casca::GrupoNavegacao::novo("Piano Tutor", vec![item])
    }

    // --- árvore do Curso de tutor ---

    #[test]
    fn arvore_de_tutor_tem_tres_niveis_com_rota_propria() {
        let (_d, c) = curso_sintetico();
        let g = item_cursos(
            &c,
            &ProgressoCurso::default(),
            true,
            &fabrica(),
            &AulasVistas::default(),
        );
        assert_eq!(g.rotulo, "Cursos");
        assert_eq!(g.id.as_deref(), Some(ROTA_FICHA));
        assert_eq!(g.topo.as_deref(), Some(ID_TOPO_SELETOR));
        assert_eq!(g.rota.como_texto(), ROTA_FICHA);
        let secao = &g.filhos[0];
        assert_eq!(secao.rota.como_texto(), format!("cursos:{ID_CURSO}:s03"));
        assert_eq!(
            rotulos(&secao.filhos),
            ["Aula 12: Para assistir", "Aula 14: Cinco notas"]
        );
        let aula = &secao.filhos[1];
        assert_eq!(
            aula.rota.como_texto(),
            format!("cursos:{ID_CURSO}:s03:s03-a14")
        );
        assert!(!aula.pasta, "a Aula com Exercícios tem rota e filhos");
        let ex = &aula.filhos[0];
        assert_eq!(
            ex.rota.como_texto(),
            format!("cursos:{ID_CURSO}:s03:s03-a14:cinco-notas")
        );
        assert_eq!(g.profundidade(), 4, "Cursos › Seção › Aula › Exercício");
        assert!(bancada_casca::navegacao::validar(&[no_menu(g)]).is_empty());
    }

    #[test]
    fn rotas_e_ids_sao_unicos_e_estaveis_entre_montagens() {
        let (_d, c) = curso_sintetico();
        let monta = || {
            item_cursos(
                &c,
                &ProgressoCurso::default(),
                true,
                &fabrica(),
                &AulasVistas::default(),
            )
        };
        let (a, b) = (monta(), monta());
        assert_eq!(a, b);
        let mut vistas = std::collections::HashSet::new();
        for i in bancada_casca::navegacao::itens_com_rota(&[no_menu(a)]) {
            assert!(
                vistas.insert(i.rota.como_texto().to_owned()),
                "{:?}",
                i.rota
            );
            assert_eq!(i.id.as_deref(), Some(i.rota.como_texto()));
        }
    }

    #[test]
    fn aula_e_secao_vistas_ganham_o_check_na_frente() {
        use crate::aula_vista::Marca;
        let (_d, c) = curso_sintetico();
        let mut p = ProgressoCurso::default();
        let mut v = AulasVistas::default();
        let rotulos_da = |p: &ProgressoCurso, v: &AulasVistas| {
            let g = item_cursos(&c, p, false, &fabrica(), v);
            let s = &g.filhos[0];
            (
                s.rotulo.clone(),
                s.filhos[0].rotulo.clone(),
                s.filhos[1].rotulo.clone(),
            )
        };
        let (secao, a12, a14) = rotulos_da(&p, &v);
        assert_eq!(
            (secao.as_str(), a12.as_str(), a14.as_str()),
            (
                "Seção 3: Mão direita",
                "Aula 12: Para assistir",
                "Aula 14: Cinco notas"
            )
        );
        // Vídeo da a12 visto (sem Exercícios): ✅ nela, ainda não na Seção.
        v.acrescentar("s03-a12", 95.0, 100.0);
        let (secao, a12, a14) = rotulos_da(&p, &v);
        assert!(a12.starts_with("✅ Aula 12"), "{a12}");
        assert!(!a14.starts_with("✅") && !secao.starts_with("✅"));
        // Marcada à mão, mas com Exercícios por concluir: sem ✅.
        v.definir_marca("s03-a14", Some(Marca::Marcada));
        assert!(!rotulos_da(&p, &v).2.starts_with("✅"));
        // Concluídos os 2 aprovados: ✅ na Aula e na Seção.
        let ids: Vec<String> = c.arvore[0].licoes[1]
            .visiveis(false)
            .map(|x| x.id.clone())
            .collect();
        for id in &ids {
            assert!(p.registrar(id, 95.0));
        }
        let (secao, _, a14) = rotulos_da(&p, &v);
        assert!(a14.starts_with("✅ Aula 14"), "{a14}");
        assert!(secao.starts_with("✅ Seção 3"), "{secao}");
        // Desmarcar força não vista.
        v.definir_marca("s03-a14", Some(Marca::Desmarcada));
        let (secao, _, a14) = rotulos_da(&p, &v);
        assert!(!a14.starts_with("✅") && !secao.starts_with("✅"));
    }

    #[test]
    fn contagem_so_na_aula_com_os_exercicios_que_faltam() {
        let (_d, c) = curso_sintetico();
        let mut p = ProgressoCurso::default();
        // Com não revisados: 4 praticáveis (2 aprovados, hipótese e em revisão).
        let g = item_cursos(&c, &p, true, &fabrica(), &AulasVistas::default());
        let secao = &g.filhos[0];
        let (a12, a14) = (&secao.filhos[0], &secao.filhos[1]);
        assert_eq!(secao.contagem, None, "a Seção mostra a soma dos filhos");
        assert_eq!(a12.contagem, None, "Aula só de vídeo não tem o que faltar");
        assert_eq!(a14.contagem, Some(4));
        assert!(a14.filhos.iter().all(|x| x.contagem.is_none()));
        assert_eq!(secao.contagem_fechado(), Some(4));
        assert_eq!(g.contagem_fechado(), Some(4), "nada contado duas vezes");
        // Concluir um tira um da conta.
        assert!(p.registrar("cinco-notas", 95.0));
        let g = item_cursos(&c, &p, true, &fabrica(), &AulasVistas::default());
        assert_eq!(g.contagem_fechado(), Some(3));
        // Sem não revisados: só os 2 aprovados contam (e 1 já feito).
        let g = item_cursos(&c, &p, false, &fabrica(), &AulasVistas::default());
        assert_eq!(g.contagem_fechado(), Some(1));
    }

    #[test]
    fn contagem_some_quando_nada_falta() {
        let (_d, c) = curso_sintetico();
        let mut p = ProgressoCurso::default();
        for x in ["cinco-notas", "ida-e-volta"] {
            p.registrar(x, 100.0);
        }
        let g = item_cursos(&c, &p, false, &fabrica(), &AulasVistas::default());
        assert_eq!(g.contagem_fechado(), None);
    }

    #[test]
    fn exercicio_concluido_leva_a_marca_no_rotulo() {
        let (_d, c) = curso_sintetico();
        let mut p = ProgressoCurso::default();
        p.registrar("cinco-notas", 90.0);
        let g = item_cursos(&c, &p, false, &fabrica(), &AulasVistas::default());
        let ex = &g.filhos[0].filhos[1].filhos;
        assert_eq!(
            ex[0].rotulo,
            format!("{MARCA_CONCLUIDO} Cinco notas no piano")
        );
        assert_eq!(ex[1].rotulo, "Ida e volta (chamada e resposta)");
    }

    #[test]
    fn nao_revisado_aparece_com_selo_so_com_a_preferencia_ligada() {
        let (_d, c) = curso_sintetico();
        let p = ProgressoCurso::default();
        let ligada = item_cursos(&c, &p, true, &fabrica(), &AulasVistas::default());
        let ex = &ligada.filhos[0].filhos[1].filhos;
        assert_eq!(
            rotulos(ex),
            [
                "Cinco notas no piano",
                "Ida e volta (chamada e resposta)",
                &format!("Ainda hipótese · {SELO_NAO_REVISADO}"),
                &format!("Em revisão · {SELO_NAO_REVISADO}"),
            ],
            "rejeitada nunca aparece"
        );
        let desligada = item_cursos(&c, &p, false, &fabrica(), &AulasVistas::default());
        let ex = &desligada.filhos[0].filhos[1].filhos;
        assert_eq!(
            rotulos(ex),
            ["Cinco notas no piano", "Ida e volta (chamada e resposta)"]
        );
        assert!(
            ex.iter().all(|i| !i.rotulo.contains("não revisado")),
            "o item não aparece, nem com selo"
        );
    }

    // --- árvore da fábrica ---

    #[test]
    fn arvore_de_fabrica_tem_licao_e_exercicio() {
        let f = fabrica();
        let c = CursoListado::de_fabrica();
        let g = item_cursos(
            &c,
            &ProgressoCurso::default(),
            true,
            &f,
            &AulasVistas::default(),
        );
        assert_eq!(g.rota.como_texto(), ROTA_FICHA);
        let licoes = &g.filhos[..];
        assert_eq!(licoes.len(), f.licoes.len());
        let primeira = &licoes[0];
        assert_eq!(
            primeira.rota.como_texto(),
            format!("cursos:fabrica:{}", f.licoes[0].id)
        );
        assert_eq!(primeira.filhos.len(), f.faixas[0].len());
        let (feitos, total) = f.andamento_licao(0);
        assert_eq!(primeira.contagem, Some((total - feitos) as u64));
        assert!(primeira.filhos.iter().all(|x| x.contagem.is_none()));
        for it in bancada_casca::navegacao::itens_com_rota(&[no_menu(g.clone())]) {
            if it.rota.como_texto() != ROTA_FICHA {
                let d = DestinoCurso::de_rota(it.rota.como_texto()).expect("rota de destino");
                assert!(
                    destino_existe(std::slice::from_ref(&c), &f, &d),
                    "{:?}",
                    it.rota
                );
            }
        }
        assert!(bancada_casca::navegacao::validar(&[no_menu(g)]).is_empty());
    }

    #[test]
    fn fabrica_marca_concluido_e_bloqueia_o_que_depende() {
        let mut f = fabrica();
        let li = (0..f.licoes.len())
            .find(|i| f.faixas[*i].len() >= 2)
            .expect("lição com 2 exercícios");
        let primeiro = f.faixas[li].start;
        f.progresso[primeiro].concluido = true;
        let c = CursoListado::de_fabrica();
        let g = item_cursos(
            &c,
            &ProgressoCurso::default(),
            true,
            &f,
            &AulasVistas::default(),
        );
        let aula = &g.filhos[li];
        assert!(aula.filhos[0].rotulo.starts_with(MARCA_CONCLUIDO));
        // Quem tem pré-requisito por concluir aparece indisponível, com o motivo.
        let bloqueados: Vec<&ItemNavegacao> = g
            .filhos
            .iter()
            .flat_map(|l| &l.filhos)
            .filter(|x| x.indisponivel.is_some())
            .collect();
        let esperados = (0..f.exercicios.len())
            .filter(|i| !f.desbloqueado(*i))
            .count();
        assert!(esperados > 0, "a fábrica tem Exercícios com pré-requisito");
        assert_eq!(bloqueados.len(), esperados);
        for b in bloqueados {
            assert!(
                b.indisponivel
                    .as_ref()
                    .is_some_and(|x| x.selo == "bloqueado" && x.motivo.contains("conclua antes"))
            );
        }
    }

    // --- trilha ---

    fn par(e: &EloDaTrilha) -> (&str, Option<&str>) {
        (e.rotulo.as_str(), e.rota.as_deref())
    }

    #[test]
    fn trilha_do_exercicio_de_tutor_e_curso_secao_aula_exercicio() {
        let (_d, c) = curso_sintetico();
        let d = DestinoCurso::Exercicio {
            curso: ID_CURSO.into(),
            secao: Some("s03".into()),
            licao: "s03-a14".into(),
            exercicio: "cinco-notas".into(),
        };
        let t = trilha(Some(&c), &fabrica(), &d);
        let t: Vec<_> = t.iter().map(par).collect();
        assert_eq!(
            t,
            [
                ("Curso Sintético de Teste", Some("cursos")),
                ("Seção 3: Mão direita", Some("cursos:teste.sintetico:s03")),
                (
                    "Aula 14: Cinco notas",
                    Some("cursos:teste.sintetico:s03:s03-a14")
                ),
                ("Cinco notas no piano", None),
            ]
        );
    }

    #[test]
    fn trilha_para_na_pagina_atual() {
        let (_d, c) = curso_sintetico();
        let f = fabrica();
        let aula = DestinoCurso::Aula {
            curso: ID_CURSO.into(),
            secao: Some("s03".into()),
            licao: "s03-a14".into(),
        };
        let t = trilha(Some(&c), &f, &aula);
        assert_eq!(t.len(), 3);
        assert_eq!(par(&t[2]), ("Aula 14: Cinco notas", None));
        assert!(t[0].rota.is_some() && t[1].rota.is_some());
        let secao = DestinoCurso::Secao {
            curso: ID_CURSO.into(),
            secao: "s03".into(),
        };
        let t = trilha(Some(&c), &f, &secao);
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].rota, None);
        let t = trilha(Some(&c), &f, &DestinoCurso::Ficha);
        assert_eq!(t.len(), 1);
        assert_eq!(par(&t[0]), ("Curso Sintético de Teste", None));
    }

    #[test]
    fn trilha_da_fabrica_e_curso_licao_exercicio() {
        let f = fabrica();
        let c = CursoListado::de_fabrica();
        let x = &f.exercicios[0];
        let d = DestinoCurso::Exercicio {
            curso: ID_FABRICA.into(),
            secao: None,
            licao: f.licoes[x.licao].id.clone(),
            exercicio: x.id.clone(),
        };
        let t = trilha(Some(&c), &f, &d);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].rotulo, "Curso de fábrica");
        assert_eq!(t[1].rotulo, f.licoes[x.licao].titulo);
        assert!(t[1].rota.is_some());
        assert_eq!(par(&t[2]), (x.titulo.as_str(), None));
    }

    #[test]
    fn trilha_de_destino_que_sumiu_usa_os_ids() {
        let d = DestinoCurso::Exercicio {
            curso: "nao.existe".into(),
            secao: Some("s".into()),
            licao: "l".into(),
            exercicio: "x".into(),
        };
        let t = trilha(None, &fabrica(), &d);
        let rotulos: Vec<_> = t.iter().map(|e| e.rotulo.as_str()).collect();
        assert_eq!(rotulos, ["nao.existe", "s", "l", "x"]);
    }

    // --- existência do destino ---

    #[test]
    fn destino_existe_confere_curso_secao_aula_e_exercicio() {
        let (d, _) = curso_sintetico();
        let (cursos, _) = listar_cursos(Some(d.path()));
        let f = fabrica();
        let tutor = |secao: Option<&str>, licao: &str, ex: Option<&str>| match ex {
            Some(x) => DestinoCurso::Exercicio {
                curso: ID_CURSO.into(),
                secao: secao.map(Into::into),
                licao: licao.into(),
                exercicio: x.into(),
            },
            None => DestinoCurso::Aula {
                curso: ID_CURSO.into(),
                secao: secao.map(Into::into),
                licao: licao.into(),
            },
        };
        assert!(destino_existe(&cursos, &f, &DestinoCurso::Ficha));
        assert!(destino_existe(
            &cursos,
            &f,
            &tutor(Some("s03"), "s03-a14", Some("cinco-notas"))
        ));
        assert!(!destino_existe(
            &cursos,
            &f,
            &tutor(Some("s03"), "s03-a14", Some("nada"))
        ));
        assert!(!destino_existe(
            &cursos,
            &f,
            &tutor(Some("s99"), "s03-a14", None)
        ));
        assert!(!destino_existe(
            &cursos,
            &f,
            &DestinoCurso::Secao {
                curso: "outro".into(),
                secao: "s03".into()
            }
        ));
    }

    #[test]
    fn seletor_mostra_selo_com_simbolo_e_texto() {
        let (_d, c) = curso_sintetico();
        let t = texto_do_curso_no_seletor(&c);
        assert!(t.starts_with("Curso Sintético de Teste · "), "{t}");
        assert!(t.contains(c.selo.simbolo()) && t.contains(c.selo.rotulo()));
        assert_eq!(
            texto_do_curso_no_seletor(&CursoListado::de_fabrica()),
            "Curso de fábrica · [OK] do Piano Tutor"
        );
    }

    #[test]
    fn pesquisa_do_seletor_so_com_varios_cursos_e_sem_acento() {
        assert!(!seletor_tem_pesquisa(2));
        assert!(seletor_tem_pesquisa(CURSOS_PARA_PESQUISA));
        let nome = "Curso de Piano Completo para Iniciantes";
        assert!(curso_casa_com_pesquisa(nome, "Autor: Luciano Alves", ""));
        assert!(curso_casa_com_pesquisa(
            nome,
            "Autor: Luciano Alves",
            "piano luciano"
        ));
        assert!(curso_casa_com_pesquisa(
            "Curso de fábrica",
            "Autor: Piano Tutor",
            "FABRICA"
        ));
        assert!(!curso_casa_com_pesquisa(
            nome,
            "Autor: Luciano Alves",
            "violão"
        ));
    }
}
