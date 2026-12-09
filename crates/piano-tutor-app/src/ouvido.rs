//! Ouvido (treino de tocar de ouvido): a tela fica cinza, sem nada aceso no teclado, e o app toca
//! uma nota pelo som do computador, no instrumento escolhido no ribbon. O aluno toca no teclado a
//! nota que ouviu. Enquanto não responde, o som se repete a cada 5 s (4 s e 3 s nos níveis mais
//! altos). Pontos: 1 antes da primeira repetição, ¾ depois de ouvir 2 vezes, ½ depois de 3; na 4ª
//! a resposta aparece e vale 0. Errou: a nota aparece na hora no teclado e na pauta, e volta na
//! fila depois de 2 ou 3 outras. Rodadas de 20; com 85% dos pontos o nível seguinte é liberado.
//! Decisões: CONTEXT.md, seção "Ouvido".
//!
//! Primeira entrega: notas soltas e intervalos (duas notas seguidas, tocadas pelo aluno na mesma
//! ordem). Acordes, arpejos, melodias e duração entram depois, como novos níveis.

use crate::leitura::{Contagem, Historico, Sorteio, peso};
use std::collections::HashSet;
use std::ops::RangeInclusive;

/// Sons (perguntas) de uma rodada, contando as repetições da fila de erros.
pub const ITENS_POR_RODADA: usize = 20;
/// Aproveitamento mínimo (em % dos pontos possíveis) para liberar o nível seguinte.
pub const APROVEITAMENTO_PARA_SUBIR: u32 = 85;
/// Quantas vezes o som toca antes de a resposta aparecer sozinha (a seguinte é a revelação).
pub const AUDICOES_MAXIMAS: u8 = 3;
/// Quanto tempo a resposta certa fica à mostra depois de um erro (ou de esgotar as audições).
pub const REVELACAO_NS: u64 = 3_000_000_000;
/// Pausa com a tela apagada entre a revelação ou o acerto e o próximo som.
pub const PAUSA_NS: u64 = 700_000_000;
/// Duração de cada som tocado pelo app.
pub const DURACAO_SOM_MS: u64 = 1_200;
/// Nota de referência: o Dó central.
pub const REFERENCIA: u8 = 60;
/// Quanto tempo a referência ocupa no começo da rodada antes do primeiro som.
pub const REFERENCIA_NS: u64 = 2_500_000_000;
/// Tempo que o acerto fica à mostra (no teclado e na pauta): padrão e limites do ajuste no ribbon.
pub const EXIBIR_ACERTO_PADRAO_MS: u32 = 1_000;
pub const EXIBIR_ACERTO_MIN_MS: u32 = 500;
pub const EXIBIR_ACERTO_MAX_MS: u32 = 5_000;
/// Notas de aquecimento no começo da primeira rodada: as mais erradas antes de hoje.
pub const AQUECIMENTO: usize = 3;

/// Um degrau da escada de níveis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nivel {
    pub nome: &'static str,
    /// Classes de altura (0 = Dó … 11 = Si) que podem soar.
    pub classes: &'static [u8],
    /// Faixa em que o som é tocado.
    pub faixa: RangeInclusive<u8>,
    /// Exige a oitava certa (`false`: vale a mesma nota em qualquer oitava).
    pub oitava_exata: bool,
    /// O Dó de referência toca no começo da rodada.
    pub referencia: bool,
    /// Intervalo entre as repetições do som, em ms.
    pub intervalo_ms: u32,
    /// O que soa: uma nota ou um intervalo.
    pub tipo: Tipo,
}

/// O que um nível toca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    /// Uma nota de [`Nivel::classes`] dentro de [`Nivel::faixa`].
    Nota,
    /// Duas notas seguidas, separadas por um dos `semitons`.
    Intervalo {
        semitons: &'static [u8],
        /// A primeira nota é sempre o Dó central (`true`) ou uma natural sorteada na faixa.
        do_central: bool,
        /// Pode descer (a segunda abaixo da primeira) além de subir.
        desce: bool,
    },
}

/// Nome do intervalo de `semitons` (1 a 12).
pub fn nome_do_intervalo(semitons: u8) -> &'static str {
    match semitons {
        0 => "uníssono",
        1 => "2ª menor",
        2 => "2ª maior",
        3 => "3ª menor",
        4 => "3ª maior",
        5 => "4ª justa",
        6 => "trítono",
        7 => "5ª justa",
        8 => "6ª menor",
        9 => "6ª maior",
        10 => "7ª menor",
        11 => "7ª maior",
        12 => "8ª justa",
        _ => "intervalo composto",
    }
}

/// O intervalo entre as duas notas de um alvo, em semitons, e se sobe.
pub fn intervalo_de(alvo: &[u8]) -> Option<(u8, bool)> {
    let [a, b] = alvo else { return None };
    Some((a.abs_diff(*b), b >= a))
}

const DO_SOL: &[u8] = &[0, 7];
const DO_MI_SOL: &[u8] = &[0, 4, 7];
const MAIS_FA: &[u8] = &[0, 4, 5, 7];
const MAIS_LA: &[u8] = &[0, 4, 5, 7, 9];
const MAIS_RE: &[u8] = &[0, 2, 4, 5, 7, 9];
const ESCALA_DE_DO: &[u8] = &[0, 2, 4, 5, 7, 9, 11];
const MAIS_FA_SUST: &[u8] = &[0, 2, 4, 5, 6, 7, 9, 11];
const MAIS_SI_BEMOL: &[u8] = &[0, 2, 4, 5, 6, 7, 9, 10, 11];
const MAIS_DO_SUST: &[u8] = &[0, 1, 2, 4, 5, 6, 7, 9, 10, 11];
const MAIS_MI_BEMOL: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11];
const CROMATICA: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// Uma oitava a partir do Dó central.
const OITAVA_CENTRAL: RangeInclusive<u8> = 60..=71;
/// Duas oitavas: do Dó abaixo do central ao Si acima dele.
const DUAS_OITAVAS: RangeInclusive<u8> = 48..=71;
/// Três oitavas: do Dó abaixo do central ao Si duas oitavas acima.
const TRES_OITAVAS: RangeInclusive<u8> = 48..=83;

const INT_DO_1: &[u8] = &[4, 7, 12];
const INT_DO_2: &[u8] = &[2, 4, 5, 7, 12];
const INT_DO_3: &[u8] = &[2, 4, 5, 7, 9, 11, 12];
const TODOS_OS_INTERVALOS: &[u8] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

/// A escada: uma nota nova por nível (Dó e Sol, Mi, Fá, Lá, Ré, Si), em qualquer oitava; depois
/// a oitava certa; depois as pretas uma a uma; por fim mais rápido, mais largo e sem referência.
/// Depois os intervalos (duas notas seguidas, sempre na oitava certa): a partir do Dó central,
/// do mais fácil de ouvir (3ª maior, 5ª, oitava) aos 12; de qualquer nota; subindo e descendo.
pub const NIVEIS: [Nivel; 23] = [
    Nivel {
        nome: "Dó e Sol",
        classes: DO_SOL,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Mi (Dó, Mi, Sol)",
        classes: DO_MI_SOL,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Fá",
        classes: MAIS_FA,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Lá",
        classes: MAIS_LA,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Ré",
        classes: MAIS_RE,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Si: escala de Dó",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "Escala de Dó (4 s)",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: false,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "Escala de Dó, oitava certa (2 oitavas)",
        classes: ESCALA_DE_DO,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Fá♯",
        classes: MAIS_FA_SUST,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Si♭",
        classes: MAIS_SI_BEMOL,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Dó♯",
        classes: MAIS_DO_SUST,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Mi♭",
        classes: MAIS_MI_BEMOL,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "+ Sol♯: as 12 notas",
        classes: CROMATICA,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "As 12 notas (3 s)",
        classes: CROMATICA,
        faixa: DUAS_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 3000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "As 12 notas em 3 oitavas (3 s)",
        classes: CROMATICA,
        faixa: TRES_OITAVAS,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 3000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "Sem o Dó de referência (3 s)",
        classes: CROMATICA,
        faixa: TRES_OITAVAS,
        oitava_exata: true,
        referencia: false,
        intervalo_ms: 3000,
        tipo: Tipo::Nota,
    },
    Nivel {
        nome: "Intervalos do Dó: 3ª maior, 5ª e 8ª",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Intervalo {
            semitons: INT_DO_1,
            do_central: true,
            desce: false,
        },
    },
    Nivel {
        nome: "Intervalos do Dó: + 2ª maior e 4ª",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Intervalo {
            semitons: INT_DO_2,
            do_central: true,
            desce: false,
        },
    },
    Nivel {
        nome: "Intervalos do Dó: + 6ª e 7ª maiores",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 5000,
        tipo: Tipo::Intervalo {
            semitons: INT_DO_3,
            do_central: true,
            desce: false,
        },
    },
    Nivel {
        nome: "Intervalos do Dó: os 12",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Intervalo {
            semitons: TODOS_OS_INTERVALOS,
            do_central: true,
            desce: false,
        },
    },
    Nivel {
        nome: "Intervalos de qualquer nota, subindo",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Intervalo {
            semitons: TODOS_OS_INTERVALOS,
            do_central: false,
            desce: false,
        },
    },
    Nivel {
        nome: "Intervalos subindo e descendo",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: true,
        intervalo_ms: 4000,
        tipo: Tipo::Intervalo {
            semitons: TODOS_OS_INTERVALOS,
            do_central: false,
            desce: true,
        },
    },
    Nivel {
        nome: "Intervalos subindo e descendo, sem referência (3 s)",
        classes: ESCALA_DE_DO,
        faixa: OITAVA_CENTRAL,
        oitava_exata: true,
        referencia: false,
        intervalo_ms: 3000,
        tipo: Tipo::Intervalo {
            semitons: TODOS_OS_INTERVALOS,
            do_central: false,
            desce: true,
        },
    },
];

/// Notas que podem soar num nível (nos de intervalo, as primeiras notas possíveis), dentro da
/// faixa do teclado.
pub fn notas_do_nivel(n: &Nivel, teclado: &RangeInclusive<u8>) -> Vec<u8> {
    if let Tipo::Intervalo {
        do_central: true, ..
    } = n.tipo
    {
        return if teclado.contains(&REFERENCIA) {
            vec![REFERENCIA]
        } else {
            Vec::new()
        };
    }
    n.faixa
        .clone()
        .filter(|m| n.classes.contains(&(m % 12)) && teclado.contains(m))
        .collect()
}

/// A tecla tocada responde ao som? Nos níveis de oitava livre basta a mesma nota.
pub fn confere(n: &Nivel, alvo: u8, tocada: u8) -> bool {
    if n.oitava_exata {
        alvo == tocada
    } else {
        alvo % 12 == tocada % 12
    }
}

/// Pontos, em quartos, de um acerto depois de `audicoes` vezes ouvindo o som: 4 na primeira, 3 na
/// segunda, 2 na terceira.
pub fn quartos(audicoes: u8) -> u8 {
    match audicoes {
        0 | 1 => 4,
        2 => 3,
        3 => 2,
        _ => 0,
    }
}

/// Resultado de uma pergunta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resultado {
    /// Certo. `quartos`: 4 = 1 ponto, 3 = ¾, 2 = ½.
    Acerto { ms: u64, audicoes: u8, quartos: u8 },
    /// Tecla errada.
    Erro { tocada: u8 },
    /// Ouviu todas as vezes sem responder: a resposta apareceu.
    Esgotou,
}

impl Resultado {
    pub fn quartos(&self) -> u8 {
        match self {
            Resultado::Acerto { quartos, .. } => *quartos,
            _ => 0,
        }
    }
}

/// Uma pergunta respondida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    pub alvo: Vec<u8>,
    pub resultado: Resultado,
    /// Era uma repetição da fila de erros.
    pub repeticao: bool,
}

/// Fase da tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fase {
    /// Esperando o aluno começar.
    Parado,
    /// Começo da rodada: toca o Dó de referência.
    Referencia { ate_ns: u64 },
    /// O som tocou `audicoes` vezes; a tela está cinza, esperando a tecla. `tocadas`: quantas notas
    /// do alvo o aluno já acertou, em ordem (no intervalo, a primeira antes da segunda).
    Pergunta {
        desde_ns: u64,
        audicoes: u8,
        tocadas: usize,
    },
    /// Acertou: a nota aparece verde no teclado e na pauta.
    Acertou { ate_ns: u64 },
    /// Errou (ou esgotou): mostra a certa e a tocada.
    Revelando { tocada: Option<u8>, ate_ns: u64 },
    /// Tela apagada um instante antes do próximo som.
    Pausa { ate_ns: u64 },
    /// Rodada terminada: resumo à mostra.
    Resumo,
}

/// De onde veio a nota tocada.
pub use crate::leitura::Entrada;

/// Resumo de uma rodada terminada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumo {
    /// Pontos em quartos e o máximo possível.
    pub quartos: u32,
    pub maximo: u32,
    pub aproveitamento: u32,
    /// Acertos de primeira (1 ponto), com ¾ e com ½.
    pub de_primeira: usize,
    pub tres_quartos: usize,
    pub meio: usize,
    pub erros: usize,
    pub esgotados: usize,
    /// Sons errados ou esgotados na rodada (sem repetir), na ordem em que apareceram.
    pub erradas: Vec<Vec<u8>>,
    pub subiu: bool,
    /// Teve nota pelo teclado do notebook ou mouse: rodada só de treino.
    pub simulada: bool,
}

/// Estado do treino de Ouvido.
#[derive(Clone, Debug)]
pub struct EstadoOuvido {
    /// Índice em [`NIVEIS`] do nível escolhido.
    pub nivel: usize,
    /// Maior nível já liberado.
    pub liberado: usize,
    /// Quanto tempo o acerto fica à mostra (ajuste do ribbon).
    pub exibir_acerto_ms: u32,
    /// Histórico das notas soltas, por nota MIDI.
    pub historico: Historico,
    /// Histórico dos intervalos, pelo tamanho em semitons (1 a 12).
    pub historico_intervalos: Historico,
    pub fase: Fase,
    /// O som da pergunta: uma nota, ou duas (o intervalo, na ordem em que soam). Vazio fora dela.
    pub alvo: Vec<u8>,
    pub alvo_e_repeticao: bool,
    pub respostas: Vec<Resposta>,
    pub ultimo_resumo: Option<Resumo>,
    /// Sons que a tela deve tocar agora, cada um uma sequência de notas (a lógica não fala com o
    /// áudio).
    sons: Vec<Vec<u8>>,
    fila: Vec<(usize, Vec<u8>)>,
    aquecimento: Vec<u8>,
    aquecido: bool,
    simulada: bool,
    sorteio: Sorteio,
    pub hoje: u32,
    historico_texto: String,
    historico_intervalos_texto: String,
}

impl Default for EstadoOuvido {
    fn default() -> Self {
        Self::novo(0xD1B5_4A32_D192_ED03, 0)
    }
}

impl EstadoOuvido {
    pub fn novo(semente: u64, hoje: u32) -> Self {
        Self {
            nivel: 0,
            liberado: 0,
            exibir_acerto_ms: EXIBIR_ACERTO_PADRAO_MS,
            historico: Historico::default(),
            historico_intervalos: Historico::default(),
            fase: Fase::Parado,
            alvo: Vec::new(),
            alvo_e_repeticao: false,
            respostas: Vec::new(),
            ultimo_resumo: None,
            sons: Vec::new(),
            fila: Vec::new(),
            aquecimento: Vec::new(),
            aquecido: false,
            simulada: false,
            sorteio: Sorteio::novo(semente),
            hoje,
            historico_texto: String::new(),
            historico_intervalos_texto: String::new(),
        }
    }

    pub fn nivel_atual(&self) -> &'static Nivel {
        &NIVEIS[self.nivel.min(NIVEIS.len() - 1)]
    }

    pub fn rodando(&self) -> bool {
        !matches!(self.fase, Fase::Parado | Fase::Resumo)
    }

    pub fn historico_texto(&self) -> &str {
        &self.historico_texto
    }

    pub fn definir_historico(&mut self, h: Historico) {
        self.historico = h;
        self.historico_texto = self.historico.texto();
    }

    pub fn historico_intervalos_texto(&self) -> &str {
        &self.historico_intervalos_texto
    }

    pub fn definir_historico_intervalos(&mut self, h: Historico) {
        self.historico_intervalos = h;
        self.historico_intervalos_texto = self.historico_intervalos.texto();
    }

    /// O nível toca intervalos?
    pub fn de_intervalo(&self) -> bool {
        matches!(self.nivel_atual().tipo, Tipo::Intervalo { .. })
    }

    /// Chave de um alvo no histórico: a nota, ou o tamanho do intervalo em semitons.
    fn chave(alvo: &[u8]) -> Option<u8> {
        match alvo {
            [m] => Some(*m),
            _ => intervalo_de(alvo).map(|(s, _)| s),
        }
    }

    /// Ajusta o tempo de exibição do acerto, dentro dos limites.
    pub fn definir_exibir_acerto(&mut self, ms: u32) {
        self.exibir_acerto_ms = ms.clamp(EXIBIR_ACERTO_MIN_MS, EXIBIR_ACERTO_MAX_MS);
    }

    /// Tira os sons pendentes (a tela os toca).
    pub fn sons_a_tocar(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.sons)
    }

    /// Pede o Dó de referência (botão "Ouvir o Dó"); não muda a pontuação.
    pub fn ouvir_referencia(&mut self) {
        if self.nivel_atual().referencia {
            self.sons.push(vec![REFERENCIA]);
        }
    }

    /// Toca de novo o som da pergunta sem esperar a repetição: conta como mais uma audição.
    pub fn repetir_agora(&mut self, agora: u64) {
        let intervalo = self.intervalo_ns();
        let som = self.alvo.clone();
        if let Fase::Pergunta {
            desde_ns, audicoes, ..
        } = &mut self.fase
            && *audicoes < AUDICOES_MAXIMAS
            && !som.is_empty()
        {
            // Desloca o começo para que a próxima repetição automática venha um intervalo depois.
            *desde_ns = agora.saturating_sub(u64::from(*audicoes) * intervalo);
            *audicoes += 1;
            self.sons.push(som);
        }
    }

    pub fn escolher_nivel(&mut self, i: usize) {
        self.nivel = i.min(NIVEIS.len() - 1);
        self.parar();
    }

    /// PgUp/PgDn: vai ao nível anterior (`proximo = false`) ou ao próximo, liberado ou não,
    /// como no menu de níveis. Não sai dos extremos nem interrompe uma rodada em andamento
    /// (pare antes); o Enter começa a rodada no nível escolhido. Diz se mudou.
    pub fn ir_ao_nivel_vizinho(&mut self, proximo: bool) -> bool {
        if self.rodando() {
            return false;
        }
        let alvo = if proximo {
            self.nivel + 1
        } else {
            self.nivel.wrapping_sub(1)
        };
        if alvo >= NIVEIS.len() {
            return false;
        }
        self.escolher_nivel(alvo);
        true
    }

    pub fn parar(&mut self) {
        self.fase = Fase::Parado;
        self.alvo.clear();
        self.respostas.clear();
        self.fila.clear();
        self.aquecimento.clear();
        self.sons.clear();
    }

    fn intervalo_ns(&self) -> u64 {
        u64::from(self.nivel_atual().intervalo_ms) * 1_000_000
    }

    /// Começa uma rodada nova. `hoje` é o dia local (AAAAMMDD).
    pub fn comecar(&mut self, agora: u64, teclado: &RangeInclusive<u8>, hoje: u32) {
        self.hoje = hoje;
        self.respostas.clear();
        self.fila.clear();
        self.simulada = false;
        self.ultimo_resumo = None;
        self.aquecimento = if self.aquecido {
            Vec::new()
        } else {
            self.aquecido = true;
            self.notas_de_aquecimento(teclado)
        };
        if self.nivel_atual().referencia {
            self.sons.push(vec![REFERENCIA]);
            self.fase = Fase::Referencia {
                ate_ns: agora + REFERENCIA_NS,
            };
        } else {
            self.proxima(agora, teclado);
        }
    }

    fn notas_de_aquecimento(&self, teclado: &RangeInclusive<u8>) -> Vec<u8> {
        if self.de_intervalo() {
            return Vec::new();
        }
        let notas = notas_do_nivel(self.nivel_atual(), teclado);
        let antes = self.historico.antes_de(self.hoje);
        let mut erradas: Vec<(u8, f32, u32)> = notas
            .iter()
            .filter_map(|m| {
                antes
                    .get(m)
                    .filter(|c| c.erros > 0)
                    .map(|c| (*m, c.taxa_de_erro(), c.erros))
            })
            .collect();
        erradas.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        let mut r: Vec<u8> = erradas.into_iter().take(AQUECIMENTO).map(|e| e.0).collect();
        r.reverse();
        r
    }

    fn proxima(&mut self, agora: u64, teclado: &RangeInclusive<u8>) {
        let i = self.respostas.len();
        if i >= ITENS_POR_RODADA {
            self.terminar();
            return;
        }
        let anterior = std::mem::take(&mut self.alvo);
        if let Some(pos) = self.fila.iter().position(|(quando, _)| *quando <= i) {
            self.alvo = self.fila.remove(pos).1;
            self.alvo_e_repeticao = true;
        } else if let Some(m) = self.aquecimento.pop() {
            self.alvo = vec![m];
            self.alvo_e_repeticao = false;
        } else {
            self.alvo = self.sortear(teclado, &anterior);
            self.alvo_e_repeticao = false;
        }
        if self.alvo.is_empty() {
            // Nada do nível cabe no teclado.
            self.fase = Fase::Parado;
            return;
        }
        self.sons.push(self.alvo.clone());
        self.fase = Fase::Pergunta {
            desde_ns: agora,
            audicoes: 1,
            tocadas: 0,
        };
    }

    fn sortear(&mut self, teclado: &RangeInclusive<u8>, anterior: &[u8]) -> Vec<u8> {
        let n = self.nivel_atual();
        let primeiras = notas_do_nivel(n, teclado);
        match n.tipo {
            Tipo::Nota => {
                let stats = self.historico.por_nota(None);
                // Peso pelo histórico; o limite de tempo é o primeiro intervalo.
                let peso_de = |m: u8| peso(stats.get(&m), n.intervalo_ms);
                let evitar = match anterior {
                    [m] => Some(*m),
                    _ => None,
                };
                self.sorteio
                    .com_peso(&primeiras, peso_de, evitar)
                    .into_iter()
                    .collect()
            }
            Tipo::Intervalo {
                semitons, desce, ..
            } => {
                let stats = self.historico_intervalos.por_nota(None);
                let peso_de = |s: u8| peso(stats.get(&s), n.intervalo_ms);
                let evitar = intervalo_de(anterior).map(|(s, _)| s);
                // Sorteia o tamanho (pelo histórico), depois a direção e a primeira nota que cabe.
                for _ in 0..8 {
                    let Some(s) = self.sorteio.com_peso(semitons, peso_de, evitar) else {
                        return Vec::new();
                    };
                    let sobe = !desce || self.sorteio.ate(2) == 0;
                    let segunda = |a: u8| {
                        if sobe {
                            a.checked_add(s)
                        } else {
                            a.checked_sub(s)
                        }
                    };
                    let cabem: Vec<u8> = primeiras
                        .iter()
                        .copied()
                        .filter(|a| segunda(*a).is_some_and(|b| teclado.contains(&b)))
                        .collect();
                    if cabem.is_empty() {
                        continue;
                    }
                    let a = cabem[self.sorteio.ate(cabem.len())];
                    if let Some(b) = segunda(a) {
                        return vec![a, b];
                    }
                }
                Vec::new()
            }
        }
    }

    /// Uma tecla foi apertada.
    pub fn nota(&mut self, m: u8, agora: u64, entrada: Entrada) {
        let Fase::Pergunta {
            desde_ns,
            audicoes,
            tocadas,
        } = self.fase
        else {
            return;
        };
        let Some(&esperada) = self.alvo.get(tocadas) else {
            return;
        };
        if entrada == Entrada::Simulada {
            self.simulada = true;
        }
        if !confere(self.nivel_atual(), esperada, m) {
            self.responder(Resultado::Erro { tocada: m }, entrada);
            self.revelar(Some(m), agora);
            return;
        }
        if tocadas + 1 < self.alvo.len() {
            self.fase = Fase::Pergunta {
                desde_ns,
                audicoes,
                tocadas: tocadas + 1,
            };
            return;
        }
        let ms = agora.saturating_sub(desde_ns) / 1_000_000;
        let q = quartos(audicoes);
        self.responder(
            Resultado::Acerto {
                ms,
                audicoes,
                quartos: q,
            },
            entrada,
        );
        self.fase = Fase::Acertou {
            ate_ns: agora + u64::from(self.exibir_acerto_ms) * 1_000_000,
        };
    }

    fn revelar(&mut self, tocada: Option<u8>, agora: u64) {
        if !self.alvo.is_empty() {
            let volta = self.respostas.len() + 2 + self.sorteio.ate(2);
            self.fila.push((volta, self.alvo.clone()));
            // Na revelação o som toca mais uma vez, junto com a resposta à mostra.
            self.sons.push(self.alvo.clone());
        }
        self.fase = Fase::Revelando {
            tocada,
            ate_ns: agora + REVELACAO_NS,
        };
    }

    fn responder(&mut self, resultado: Resultado, entrada: Entrada) {
        let alvo = self.alvo.clone();
        let Some(chave) = Self::chave(&alvo) else {
            return;
        };
        if entrada == Entrada::Midi && !self.simulada {
            let intervalo = alvo.len() > 1;
            let historico = if intervalo {
                &mut self.historico_intervalos
            } else {
                &mut self.historico
            };
            historico.registrar(self.hoje, chave, |c: &mut Contagem| {
                c.tentativas += 1;
                match &resultado {
                    Resultado::Acerto { ms, quartos, .. } => {
                        c.soma_ms += ms;
                        if *quartos < 4 {
                            // "Lento": acertou, mas precisou ouvir de novo.
                            c.lentos += 1;
                        }
                    }
                    Resultado::Erro { .. } | Resultado::Esgotou => c.erros += 1,
                }
            });
            if intervalo {
                self.historico_intervalos_texto = self.historico_intervalos.texto();
            } else {
                self.historico_texto = self.historico.texto();
            }
        }
        self.respostas.push(Resposta {
            alvo,
            resultado,
            repeticao: self.alvo_e_repeticao,
        });
    }

    /// Avança o tempo: repete o som, revela quando esgota, passa à próxima.
    pub fn atualizar(&mut self, agora: u64, teclado: &RangeInclusive<u8>) {
        let intervalo = self.intervalo_ns();
        match self.fase {
            Fase::Referencia { ate_ns } if agora >= ate_ns => self.proxima(agora, teclado),
            Fase::Pergunta {
                desde_ns,
                audicoes,
                tocadas,
            } => {
                let devido = desde_ns.saturating_add(u64::from(audicoes) * intervalo);
                if agora < devido {
                    return;
                }
                if audicoes >= AUDICOES_MAXIMAS {
                    // Sem resposta (só em MIDI real o histórico conta; o teclado de treino não
                    // passou por aqui, então vale como a rodada estiver).
                    let entrada = if self.simulada {
                        Entrada::Simulada
                    } else {
                        Entrada::Midi
                    };
                    self.responder(Resultado::Esgotou, entrada);
                    self.revelar(None, agora);
                } else if !self.alvo.is_empty() {
                    self.sons.push(self.alvo.clone());
                    self.fase = Fase::Pergunta {
                        desde_ns,
                        audicoes: audicoes + 1,
                        tocadas,
                    };
                }
            }
            Fase::Acertou { ate_ns } | Fase::Revelando { ate_ns, .. } if agora >= ate_ns => {
                self.fase = Fase::Pausa {
                    ate_ns: agora + PAUSA_NS,
                };
            }
            Fase::Pausa { ate_ns } if agora >= ate_ns => self.proxima(agora, teclado),
            _ => {}
        }
    }

    /// Pula a revelação, o acerto ou a pausa (Enter).
    pub fn continuar(&mut self, agora: u64, teclado: &RangeInclusive<u8>) {
        if matches!(
            self.fase,
            Fase::Revelando { .. }
                | Fase::Acertou { .. }
                | Fase::Pausa { .. }
                | Fase::Referencia { .. }
        ) {
            self.proxima(agora, teclado);
        }
    }

    fn terminar(&mut self) {
        let conta = |q: u8| {
            self.respostas
                .iter()
                .filter(
                    |r| matches!(r.resultado, Resultado::Acerto { quartos, .. } if quartos == q),
                )
                .count()
        };
        let (de_primeira, tres_quartos, meio) = (conta(4), conta(3), conta(2));
        let erros = self
            .respostas
            .iter()
            .filter(|r| matches!(r.resultado, Resultado::Erro { .. }))
            .count();
        let esgotados = self
            .respostas
            .iter()
            .filter(|r| r.resultado == Resultado::Esgotou)
            .count();
        let quartos: u32 = self
            .respostas
            .iter()
            .map(|r| u32::from(r.resultado.quartos()))
            .sum();
        let maximo = (self.respostas.len().max(1) * 4) as u32;
        let aproveitamento = quartos * 100 / maximo;
        let mut vistas: HashSet<Vec<u8>> = HashSet::new();
        let erradas: Vec<Vec<u8>> = self
            .respostas
            .iter()
            .filter(|r| r.resultado.quartos() == 0)
            .filter(|r| vistas.insert(r.alvo.clone()))
            .map(|r| r.alvo.clone())
            .collect();
        let subiu = !self.simulada
            && aproveitamento >= APROVEITAMENTO_PARA_SUBIR
            && self.nivel + 1 < NIVEIS.len();
        if subiu {
            self.nivel += 1;
            self.liberado = self.liberado.max(self.nivel);
        }
        self.ultimo_resumo = Some(Resumo {
            quartos,
            maximo,
            aproveitamento,
            de_primeira,
            tres_quartos,
            meio,
            erros,
            esgotados,
            erradas,
            subiu,
            simulada: self.simulada,
        });
        self.fase = Fase::Resumo;
        self.alvo.clear();
        self.fila.clear();
    }
}

/// Pontos de quartos em texto: "1", "¾", "½", "0".
pub fn pontos_em_texto(quartos: u8) -> &'static str {
    match quartos {
        4 => "1",
        3 => "¾",
        2 => "½",
        1 => "¼",
        _ => "0",
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::leitura::natural;

    const TECLADO: RangeInclusive<u8> = 36..=96;
    const S: u64 = 1_000_000_000;

    fn estado() -> EstadoOuvido {
        EstadoOuvido::novo(7, 20261209)
    }

    /// Começa e passa da referência, chegando à primeira pergunta no instante `t`.
    fn ate_a_pergunta(o: &mut EstadoOuvido) -> u64 {
        // Relógio longe do zero, como o de verdade (as contas para trás não batem no piso).
        let t0 = 100 * S;
        o.comecar(t0, &TECLADO, 20261209);
        assert_eq!(
            o.sons_a_tocar(),
            vec![vec![REFERENCIA]],
            "a rodada começa pelo Dó"
        );
        let t = t0 + REFERENCIA_NS;
        o.atualizar(t, &TECLADO);
        assert!(matches!(o.fase, Fase::Pergunta { audicoes: 1, .. }));
        let sons = o.sons_a_tocar();
        assert_eq!(sons.len(), 1);
        assert_eq!(sons[0], o.alvo);
        t
    }

    #[test]
    fn primeiro_nivel_so_tem_do_e_sol_na_oitava_central() {
        assert_eq!(notas_do_nivel(&NIVEIS[0], &TECLADO), vec![60, 67]);
    }

    #[test]
    fn cada_nivel_da_escada_de_notas_soma_uma_nota() {
        for i in 1..6 {
            assert_eq!(
                NIVEIS[i].classes.len(),
                NIVEIS[i - 1].classes.len() + 1,
                "nível {i}"
            );
        }
        for i in 8..13 {
            assert_eq!(
                NIVEIS[i].classes.len(),
                NIVEIS[i - 1].classes.len() + 1,
                "nível {i}"
            );
        }
        assert_eq!(NIVEIS[12].classes.len(), 12);
    }

    #[test]
    fn intervalo_comeca_em_5_s_e_cai_para_3() {
        assert_eq!(NIVEIS[0].intervalo_ms, 5000);
        // Cada escada (notas, intervalos) recomeça em 5 s e só aperta.
        for escada in [&NIVEIS[..16], &NIVEIS[16..]] {
            assert_eq!(escada[0].intervalo_ms, 5000);
            assert!(
                escada
                    .windows(2)
                    .all(|w| w[1].intervalo_ms <= w[0].intervalo_ms)
            );
        }
        assert_eq!(NIVEIS[NIVEIS.len() - 1].intervalo_ms, 3000);
        assert!(!NIVEIS[NIVEIS.len() - 1].referencia);
    }

    #[test]
    fn oitava_livre_no_comeco_e_exata_depois() {
        assert!(confere(&NIVEIS[0], 67, 55));
        assert!(!confere(&NIVEIS[0], 67, 60));
        assert!(!confere(&NIVEIS[7], 67, 55));
        assert!(confere(&NIVEIS[7], 67, 67));
    }

    #[test]
    fn acerto_de_primeira_vale_1() {
        let mut o = estado();
        let t = ate_a_pergunta(&mut o);
        let alvo = o.alvo[0];
        o.nota(alvo + 12, t + S, Entrada::Midi);
        assert_eq!(
            o.respostas[0].resultado,
            Resultado::Acerto {
                ms: 1000,
                audicoes: 1,
                quartos: 4
            }
        );
        assert!(matches!(o.fase, Fase::Acertou { .. }));
    }

    #[test]
    fn repete_a_cada_intervalo_e_cai_para_tres_quartos_e_meio() {
        let mut o = estado();
        let t = ate_a_pergunta(&mut o);
        let alvo = o.alvo[0];
        o.atualizar(t + 4 * S, &TECLADO);
        assert!(o.sons_a_tocar().is_empty(), "antes de 5 s não repete");
        o.atualizar(t + 5 * S, &TECLADO);
        assert_eq!(o.sons_a_tocar(), vec![vec![alvo]]);
        assert!(matches!(o.fase, Fase::Pergunta { audicoes: 2, .. }));
        o.atualizar(t + 10 * S, &TECLADO);
        assert_eq!(o.sons_a_tocar(), vec![vec![alvo]]);
        o.nota(alvo, t + 11 * S, Entrada::Midi);
        assert_eq!(o.respostas[0].resultado.quartos(), 2);
    }

    #[test]
    fn na_quarta_audicao_revela_e_vale_zero() {
        let mut o = estado();
        let t = ate_a_pergunta(&mut o);
        let alvo = o.alvo[0];
        o.atualizar(t + 5 * S, &TECLADO);
        o.atualizar(t + 10 * S, &TECLADO);
        o.sons_a_tocar();
        o.atualizar(t + 15 * S, &TECLADO);
        assert_eq!(o.respostas[0].resultado, Resultado::Esgotou);
        assert!(matches!(o.fase, Fase::Revelando { tocada: None, .. }));
        assert_eq!(
            o.sons_a_tocar(),
            vec![vec![alvo]],
            "a revelação toca o som junto"
        );
        assert_eq!(o.historico.por_nota(None)[&alvo].erros, 1);
    }

    #[test]
    fn erro_revela_na_hora_e_a_nota_volta_depois_de_2_ou_3() {
        let mut o = estado();
        let t = ate_a_pergunta(&mut o);
        let alvo = o.alvo[0];
        let errada = if alvo.is_multiple_of(12) { 62 } else { 61 };
        o.nota(errada, t + S, Entrada::Midi);
        assert!(matches!(o.fase, Fase::Revelando { tocada: Some(e), .. } if e == errada));
        let mut agora = t + S;
        let mut voltou = None;
        for i in 1..6 {
            agora += REVELACAO_NS + 1;
            o.atualizar(agora, &TECLADO);
            agora += PAUSA_NS + 1;
            o.atualizar(agora, &TECLADO);
            o.sons_a_tocar();
            if o.alvo_e_repeticao {
                voltou = Some(i);
                assert_eq!(o.alvo, vec![alvo]);
                break;
            }
            let a = o.alvo[0];
            o.nota(a, agora, Entrada::Midi);
        }
        assert!(matches!(voltou, Some(3) | Some(4)), "{voltou:?}");
    }

    #[test]
    fn acerto_fica_a_mostra_pelo_tempo_do_ribbon_depois_apaga() {
        let mut o = estado();
        o.definir_exibir_acerto(5_000);
        let t = ate_a_pergunta(&mut o);
        o.nota(o.alvo[0], t, Entrada::Midi);
        o.atualizar(t + 4 * S, &TECLADO);
        assert!(matches!(o.fase, Fase::Acertou { .. }));
        o.atualizar(t + 5 * S, &TECLADO);
        assert!(
            matches!(o.fase, Fase::Pausa { .. }),
            "apaga antes do próximo"
        );
        o.definir_exibir_acerto(60_000);
        assert_eq!(o.exibir_acerto_ms, EXIBIR_ACERTO_MAX_MS);
    }

    /// Joga uma rodada inteira respondendo com `resposta(alvo)` depois de `audicoes` vezes.
    fn rodada(o: &mut EstadoOuvido, audicoes: u8, entrada: Entrada) {
        let mut agora = ate_a_pergunta(o);
        while o.rodando() {
            match o.fase {
                Fase::Pergunta {
                    audicoes: a,
                    tocadas,
                    ..
                } if a >= audicoes => {
                    let m = o.alvo[tocadas];
                    o.nota(m, agora, entrada);
                }
                _ => {
                    agora += S / 2;
                    o.atualizar(agora, &TECLADO);
                }
            }
        }
        assert_eq!(o.fase, Fase::Resumo);
    }

    #[test]
    fn rodada_de_primeira_sobe_de_nivel() {
        let mut o = estado();
        rodada(&mut o, 1, Entrada::Midi);
        let r = o.ultimo_resumo.clone().expect("rodada terminada");
        assert_eq!(r.aproveitamento, 100);
        assert_eq!(r.de_primeira, ITENS_POR_RODADA);
        assert!(r.subiu);
        assert_eq!((o.nivel, o.liberado), (1, 1));
    }

    #[test]
    fn tres_quartos_nao_alcanca_85_por_cento() {
        let mut o = estado();
        rodada(&mut o, 2, Entrada::Midi);
        let r = o.ultimo_resumo.clone().expect("rodada terminada");
        assert_eq!(r.aproveitamento, 75);
        assert!(!r.subiu);
        assert_eq!(o.nivel, 0);
    }

    #[test]
    fn pgup_pgdn_andam_um_nivel_sem_sair_dos_extremos_nem_cortar_a_rodada() {
        let mut e = estado();
        assert_eq!(e.nivel, 0);
        assert!(
            !e.ir_ao_nivel_vizinho(false),
            "não há nível antes do primeiro"
        );
        assert!(e.ir_ao_nivel_vizinho(true));
        assert_eq!(e.nivel, 1, "PgDn: próximo, mesmo ainda não liberado");
        assert!(e.ir_ao_nivel_vizinho(false));
        assert_eq!(e.nivel, 0, "PgUp: volta");
        e.escolher_nivel(NIVEIS.len() - 1);
        assert!(
            !e.ir_ao_nivel_vizinho(true),
            "não há nível depois do último"
        );
        assert_eq!(e.nivel, NIVEIS.len() - 1);
        e.escolher_nivel(1);
        e.comecar(100_000_000_000, &TECLADO, 20261209);
        assert!(e.rodando());
        assert!(
            !e.ir_ao_nivel_vizinho(false),
            "rodada em andamento não é cortada"
        );
        assert!(e.rodando());
        assert_eq!(e.nivel, 1);
    }

    #[test]
    fn teclado_do_notebook_treina_mas_nao_sobe_nem_grava() {
        let mut o = estado();
        rodada(&mut o, 1, Entrada::Simulada);
        let r = o.ultimo_resumo.clone().expect("rodada terminada");
        assert!(r.simulada && !r.subiu);
        assert!(o.historico.dias.is_empty());
    }

    #[test]
    fn repetir_agora_conta_uma_audicao() {
        let mut o = estado();
        let t = ate_a_pergunta(&mut o);
        o.repetir_agora(t + S);
        assert!(matches!(o.fase, Fase::Pergunta { audicoes: 2, .. }));
        assert_eq!(o.sons_a_tocar().len(), 1);
        // A próxima repetição automática vem um intervalo depois do pedido.
        o.atualizar(t + 5 * S, &TECLADO);
        assert!(o.sons_a_tocar().is_empty());
        o.atualizar(t + 6 * S, &TECLADO);
        assert_eq!(o.sons_a_tocar().len(), 1);
    }

    #[test]
    fn nivel_sem_referencia_comeca_direto() {
        let mut o = estado();
        o.escolher_nivel(NIVEIS.len() - 1);
        o.comecar(0, &TECLADO, 20261209);
        assert!(matches!(o.fase, Fase::Pergunta { .. }));
        o.sons_a_tocar();
        o.ouvir_referencia();
        assert!(o.sons_a_tocar().is_empty());
    }

    fn nivel_de_intervalo(o: &mut EstadoOuvido, nome: &str) {
        let i = NIVEIS
            .iter()
            .position(|n| n.nome == nome)
            .expect("nível existe");
        o.escolher_nivel(i);
    }

    #[test]
    fn intervalos_vem_depois_das_notas_e_comecam_pelo_do() {
        let primeiro = NIVEIS
            .iter()
            .position(|n| matches!(n.tipo, Tipo::Intervalo { .. }))
            .expect("tem intervalos");
        assert_eq!(primeiro, 16);
        assert!(
            NIVEIS[primeiro..]
                .iter()
                .all(|n| matches!(n.tipo, Tipo::Intervalo { .. }) && n.oitava_exata)
        );
        let mut o = estado();
        nivel_de_intervalo(&mut o, "Intervalos do Dó: 3ª maior, 5ª e 8ª");
        for _ in 0..30 {
            let a = o.sortear(&TECLADO, &[]);
            assert_eq!(a[0], 60);
            assert!(matches!(a[1], 64 | 67 | 72), "{a:?}");
        }
    }

    #[test]
    fn intervalo_pede_as_duas_notas_na_ordem() {
        let mut o = estado();
        nivel_de_intervalo(&mut o, "Intervalos do Dó: 3ª maior, 5ª e 8ª");
        let t = ate_a_pergunta(&mut o);
        let alvo = o.alvo.clone();
        assert_eq!(alvo.len(), 2);
        o.nota(alvo[0], t + S, Entrada::Midi);
        assert!(matches!(o.fase, Fase::Pergunta { tocadas: 1, .. }));
        o.nota(alvo[1], t + 2 * S, Entrada::Midi);
        assert_eq!(o.respostas[0].resultado.quartos(), 4);
        assert_eq!(o.respostas[0].alvo, alvo);
        let (s, sobe) = intervalo_de(&alvo).expect("é intervalo");
        assert!(sobe);
        assert_eq!(o.historico_intervalos.por_nota(None)[&s].tentativas, 1);
        assert!(
            o.historico.dias.is_empty(),
            "intervalo não suja o histórico das notas"
        );
    }

    #[test]
    fn intervalo_fora_de_ordem_e_erro() {
        let mut o = estado();
        nivel_de_intervalo(&mut o, "Intervalos do Dó: 3ª maior, 5ª e 8ª");
        let t = ate_a_pergunta(&mut o);
        let alvo = o.alvo.clone();
        o.nota(alvo[1], t + S, Entrada::Midi);
        assert!(matches!(o.fase, Fase::Revelando { tocada: Some(m), .. } if m == alvo[1]));
        assert_eq!(o.sons_a_tocar(), vec![alvo]);
    }

    #[test]
    fn subindo_e_descendo_cabe_no_teclado_e_sorteia_os_dois_lados() {
        let mut o = estado();
        nivel_de_intervalo(&mut o, "Intervalos subindo e descendo");
        let teclado = 36..=96;
        let (mut sobe, mut desce) = (0, 0);
        for _ in 0..200 {
            let a = o.sortear(&teclado, &[]);
            let (s, cima) = intervalo_de(&a).expect("é intervalo");
            assert!((1..=12).contains(&s));
            assert!(a.iter().all(|m| teclado.contains(m)));
            assert!(natural(a[0]), "a primeira é natural");
            if cima {
                sobe += 1;
            } else {
                desce += 1;
            }
        }
        assert!(sobe > 50 && desce > 50, "{sobe} {desce}");
    }

    #[test]
    fn rodada_de_intervalos_de_primeira_sobe() {
        let mut o = estado();
        nivel_de_intervalo(&mut o, "Intervalos do Dó: 3ª maior, 5ª e 8ª");
        let antes = o.nivel;
        rodada(&mut o, 1, Entrada::Midi);
        let r = o.ultimo_resumo.clone().expect("rodada terminada");
        assert_eq!(r.aproveitamento, 100);
        assert_eq!(o.nivel, antes + 1);
    }

    #[test]
    fn nomes_dos_intervalos() {
        assert_eq!(nome_do_intervalo(4), "3ª maior");
        assert_eq!(nome_do_intervalo(6), "trítono");
        assert_eq!(nome_do_intervalo(12), "8ª justa");
        assert_eq!(intervalo_de(&[67, 60]), Some((7, false)));
        assert_eq!(intervalo_de(&[60]), None);
    }
}
