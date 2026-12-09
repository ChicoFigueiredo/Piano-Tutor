//! Leitura (treino de leitura de partitura): a tela mostra uma nota (ou duas, uma em cada mão) na
//! pauta dupla e o aluno toca a tecla exata. Sem dica (teste cego): o nome e a tecla só aparecem
//! depois de um erro. A nota errada volta na fila depois de 2 ou 3 outras; o sorteio prefere as
//! notas que o aluno mais erra. Rodadas de 20; com 90% de acertos dentro do limite de tempo o
//! nível seguinte é liberado e passa a ser o atual. Decisões: CONTEXT.md, seção "Leitura".
//!
//! Esta é a primeira entrega: só notas naturais, sem metrônomo. Acidentes, armadura, acordes e
//! ritmo entram depois, como novos níveis.

use piano_tutor_core::NotaMidi;
use piano_tutor_core::teclado::{ConfigNomes, rotulo};
use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;

/// Itens (perguntas) de uma rodada, contando as repetições da fila de erros.
pub const ITENS_POR_RODADA: usize = 20;
/// Aproveitamento mínimo (em %) para liberar o nível seguinte.
pub const APROVEITAMENTO_PARA_SUBIR: u32 = 90;
/// Quanto tempo a resposta certa fica à mostra depois de um erro.
pub const REVELACAO_NS: u64 = 2_500_000_000;
/// Pausa curta entre um acerto e a próxima nota (para ver o verde).
pub const PAUSA_ACERTO_NS: u64 = 350_000_000;
/// Notas de aquecimento no começo da primeira rodada: as mais erradas antes de hoje.
pub const AQUECIMENTO: usize = 3;
/// Dias de histórico guardados no perfil.
pub const DIAS_GUARDADOS: usize = 60;

/// Classes de altura das notas naturais (Dó, Ré, Mi, Fá, Sol, Lá, Si).
const NATURAIS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Notas-âncora da clave de sol: Dó central, Sol da clave (2ª linha), Dó do 3º espaço e Dó agudo.
pub const ANCORAS_SOL: [u8; 4] = [60, 67, 72, 84];
/// Notas-âncora da clave de fá: Dó grave, Dó do 2º espaço, Fá da clave (4ª linha), Dó central.
pub const ANCORAS_FA: [u8; 4] = [36, 48, 53, 60];
/// Faixa da clave de sol: Lá abaixo do Dó central (2 linhas suplementares) ao Dó agudo.
pub const FAIXA_SOL: RangeInclusive<u8> = 57..=84;
/// Faixa da clave de fá: Dó grave (2 linhas suplementares) ao Mi acima do Dó central.
pub const FAIXA_FA: RangeInclusive<u8> = 36..=64;

/// A nota é natural (tecla branca)?
pub fn natural(m: u8) -> bool {
    NATURAIS.contains(&(m % 12))
}

/// Posição diatônica de uma nota natural (Dó0 = 0, cada degrau soma 1). `None` para tecla preta.
pub fn diatonica(m: u8) -> Option<i32> {
    let passo = NATURAIS.iter().position(|pc| *pc == m % 12)?;
    Some(i32::from(m / 12) * 7 + passo as i32)
}

/// Em qual pauta a nota aparece: sol (mão direita) do Dó central para cima, fá abaixo dele.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Pauta {
    Sol,
    Fa,
}

impl Pauta {
    pub fn de(m: u8) -> Self {
        if m >= 60 { Pauta::Sol } else { Pauta::Fa }
    }
}

/// Claves que um nível usa.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Claves {
    Sol,
    Fa,
    /// Uma nota por vez, em qualquer das duas pautas.
    Alternadas,
    /// Duas notas juntas: uma na clave de sol (mão direita) e outra na de fá (mão esquerda).
    DuasMaos,
}

/// Um degrau da escada de níveis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nivel {
    pub nome: &'static str,
    pub claves: Claves,
    /// Distância máxima (em degraus) das notas-âncora; `None` = a faixa toda da clave.
    pub distancia: Option<u8>,
    /// Tempo máximo de um acerto que conta para subir.
    pub limite_ms: u32,
}

/// A escada de níveis da primeira entrega (notas naturais, sem tempo).
pub const NIVEIS: [Nivel; 13] = [
    Nivel {
        nome: "Sol 1: notas-âncora",
        claves: Claves::Sol,
        distancia: Some(0),
        limite_ms: 3000,
    },
    Nivel {
        nome: "Sol 2: âncoras e vizinhas",
        claves: Claves::Sol,
        distancia: Some(1),
        limite_ms: 3000,
    },
    Nivel {
        nome: "Sol 3: dois degraus das âncoras",
        claves: Claves::Sol,
        distancia: Some(2),
        limite_ms: 3000,
    },
    Nivel {
        nome: "Sol 4: clave de sol inteira",
        claves: Claves::Sol,
        distancia: None,
        limite_ms: 3000,
    },
    Nivel {
        nome: "Fá 1: notas-âncora",
        claves: Claves::Fa,
        distancia: Some(0),
        limite_ms: 3000,
    },
    Nivel {
        nome: "Fá 2: âncoras e vizinhas",
        claves: Claves::Fa,
        distancia: Some(1),
        limite_ms: 3000,
    },
    Nivel {
        nome: "Fá 3: dois degraus das âncoras",
        claves: Claves::Fa,
        distancia: Some(2),
        limite_ms: 3000,
    },
    Nivel {
        nome: "Fá 4: clave de fá inteira",
        claves: Claves::Fa,
        distancia: None,
        limite_ms: 3000,
    },
    Nivel {
        nome: "Duas claves (3 s)",
        claves: Claves::Alternadas,
        distancia: None,
        limite_ms: 3000,
    },
    Nivel {
        nome: "Duas claves (2 s)",
        claves: Claves::Alternadas,
        distancia: None,
        limite_ms: 2000,
    },
    Nivel {
        nome: "Duas claves (1 s)",
        claves: Claves::Alternadas,
        distancia: None,
        limite_ms: 1000,
    },
    Nivel {
        nome: "Duas mãos juntas (3 s)",
        claves: Claves::DuasMaos,
        distancia: None,
        limite_ms: 3000,
    },
    Nivel {
        nome: "Duas mãos juntas (2 s)",
        claves: Claves::DuasMaos,
        distancia: None,
        limite_ms: 2000,
    },
];

fn perto_das_ancoras(m: u8, ancoras: &[u8], distancia: Option<u8>) -> bool {
    let Some(d) = distancia else { return true };
    let Some(p) = diatonica(m) else { return false };
    ancoras
        .iter()
        .filter_map(|a| diatonica(*a))
        .any(|a| (a - p).abs() <= i32::from(d))
}

fn naturais_em(
    faixa: RangeInclusive<u8>,
    ancoras: &[u8],
    distancia: Option<u8>,
    teclado: &RangeInclusive<u8>,
) -> Vec<u8> {
    faixa
        .filter(|m| natural(*m) && teclado.contains(m) && perto_das_ancoras(*m, ancoras, distancia))
        .collect()
}

/// Notas possíveis de um nível, por pauta, dentro da faixa do teclado.
pub fn notas_do_nivel(n: &Nivel, teclado: &RangeInclusive<u8>) -> (Vec<u8>, Vec<u8>) {
    let sol = || naturais_em(FAIXA_SOL, &ANCORAS_SOL, n.distancia, teclado);
    let fa = || naturais_em(FAIXA_FA, &ANCORAS_FA, n.distancia, teclado);
    match n.claves {
        Claves::Sol => (sol(), Vec::new()),
        Claves::Fa => (Vec::new(), fa()),
        Claves::Alternadas | Claves::DuasMaos => (sol(), fa()),
    }
}

/// Nome da nota na convenção escolhida no Teclado (por exemplo "Sol3" ou "Sol4").
pub fn nome(m: u8, cfg: ConfigNomes) -> String {
    NotaMidi::nova(m).map_or_else(|| format!("MIDI {m}"), |n| rotulo(n, cfg))
}

// ---------------------------------------------------------------------------------------------
// Histórico (mapa de calor e sorteio)
// ---------------------------------------------------------------------------------------------

/// Contagem de uma nota num dia.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contagem {
    pub tentativas: u32,
    pub erros: u32,
    /// Lentos: acertos acima do limite do nível.
    pub lentos: u32,
    /// Soma do tempo dos acertos (ms), para a média.
    pub soma_ms: u64,
}

impl Contagem {
    pub fn somar(&mut self, o: &Contagem) {
        self.tentativas += o.tentativas;
        self.erros += o.erros;
        self.lentos += o.lentos;
        self.soma_ms += o.soma_ms;
    }

    /// Fração de erros (0 a 1).
    pub fn taxa_de_erro(&self) -> f32 {
        if self.tentativas == 0 {
            0.0
        } else {
            self.erros as f32 / self.tentativas as f32
        }
    }

    /// Tempo médio dos acertos, em ms.
    pub fn media_ms(&self) -> Option<u64> {
        let acertos = self.tentativas.saturating_sub(self.erros);
        (acertos > 0).then(|| self.soma_ms / u64::from(acertos))
    }
}

/// Histórico por dia (AAAAMMDD) e nota MIDI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Historico {
    pub dias: BTreeMap<u32, BTreeMap<u8, Contagem>>,
}

impl Historico {
    pub fn registrar(&mut self, dia: u32, nota: u8, f: impl FnOnce(&mut Contagem)) {
        f(self.dias.entry(dia).or_default().entry(nota).or_default());
        while self.dias.len() > DIAS_GUARDADOS {
            let primeiro = *self.dias.keys().next().unwrap_or(&0);
            self.dias.remove(&primeiro);
        }
    }

    /// Soma por nota de um dia só (`Some(dia)`) ou de todos (`None`).
    pub fn por_nota(&self, dia: Option<u32>) -> BTreeMap<u8, Contagem> {
        let mut r: BTreeMap<u8, Contagem> = BTreeMap::new();
        for (d, notas) in &self.dias {
            if dia.is_some_and(|x| x != *d) {
                continue;
            }
            for (n, c) in notas {
                r.entry(*n).or_default().somar(c);
            }
        }
        r
    }

    /// Soma por nota dos dias antes de `hoje`.
    pub fn antes_de(&self, hoje: u32) -> BTreeMap<u8, Contagem> {
        let mut r: BTreeMap<u8, Contagem> = BTreeMap::new();
        for (_, notas) in self.dias.range(..hoje) {
            for (n, c) in notas {
                r.entry(*n).or_default().somar(c);
            }
        }
        r
    }

    /// Texto de uma linha para o perfil: `dia/nota:t:e:l:ms,nota:...;dia/...`.
    pub fn texto(&self) -> String {
        self.dias
            .iter()
            .map(|(d, notas)| {
                let n: Vec<String> = notas
                    .iter()
                    .map(|(m, c)| {
                        format!(
                            "{m}:{}:{}:{}:{}",
                            c.tentativas, c.erros, c.lentos, c.soma_ms
                        )
                    })
                    .collect();
                format!("{d}/{}", n.join(","))
            })
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Lê o texto de [`Historico::texto`]; partes estragadas são ignoradas.
    pub fn de_texto(t: &str) -> Self {
        let mut h = Historico::default();
        for dia in t.split(';') {
            let Some((d, notas)) = dia.split_once('/') else {
                continue;
            };
            let Ok(d) = d.trim().parse::<u32>() else {
                continue;
            };
            for item in notas.split(',') {
                let campos: Vec<&str> = item.split(':').collect();
                if campos.len() != 5 {
                    continue;
                }
                let (Ok(m), Ok(t), Ok(e), Ok(l), Ok(ms)) = (
                    campos[0].parse::<u8>(),
                    campos[1].parse::<u32>(),
                    campos[2].parse::<u32>(),
                    campos[3].parse::<u32>(),
                    campos[4].parse::<u64>(),
                ) else {
                    continue;
                };
                if m > 127 || e > t {
                    continue;
                }
                h.dias.entry(d).or_default().insert(
                    m,
                    Contagem {
                        tentativas: t,
                        erros: e,
                        lentos: l,
                        soma_ms: ms,
                    },
                );
            }
        }
        while h.dias.len() > DIAS_GUARDADOS {
            let primeiro = *h.dias.keys().next().unwrap_or(&0);
            h.dias.remove(&primeiro);
        }
        h
    }
}

// ---------------------------------------------------------------------------------------------
// Sorteio
// ---------------------------------------------------------------------------------------------

/// Gerador pseudoaleatório simples (xorshift), semeável para os testes.
#[derive(Clone, Debug)]
pub struct Sorteio(u64);

impl Sorteio {
    pub fn novo(semente: u64) -> Self {
        Sorteio(semente | 1)
    }

    pub fn proximo(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Índice em `0..n` (n > 0).
    pub fn ate(&mut self, n: usize) -> usize {
        (self.proximo() % n.max(1) as u64) as usize
    }

    /// Escolhe de `opcoes` com peso; `evitar` só é escolhida se for a única opção.
    pub fn com_peso(
        &mut self,
        opcoes: &[u8],
        peso: impl Fn(u8) -> f32,
        evitar: Option<u8>,
    ) -> Option<u8> {
        let candidatas: Vec<u8> = if opcoes.len() > 1 {
            opcoes
                .iter()
                .copied()
                .filter(|o| Some(*o) != evitar)
                .collect()
        } else {
            opcoes.to_vec()
        };
        let pesos: Vec<f32> = candidatas.iter().map(|o| peso(*o).max(0.01)).collect();
        let total: f32 = pesos.iter().sum();
        if candidatas.is_empty() {
            return None;
        }
        let mut alvo = (self.proximo() % 1_000_000) as f32 / 1_000_000.0 * total;
        for (o, p) in candidatas.iter().zip(&pesos) {
            if alvo < *p {
                return Some(*o);
            }
            alvo -= p;
        }
        candidatas.last().copied()
    }
}

/// Peso de sorteio de uma nota: notas mais erradas (ou lentas) aparecem mais.
pub fn peso(c: Option<&Contagem>, limite_ms: u32) -> f32 {
    let Some(c) = c else { return 1.5 };
    let lenta = c.media_ms().is_some_and(|m| m > u64::from(limite_ms));
    1.0 + 4.0 * c.taxa_de_erro() + if lenta { 1.0 } else { 0.0 }
}

// ---------------------------------------------------------------------------------------------
// A rodada
// ---------------------------------------------------------------------------------------------

/// O que foi pedido numa pergunta: uma nota ou duas (uma em cada mão), em ordem crescente, cada
/// uma com a pauta em que aparece (Dó central e vizinhas podem estar em qualquer das duas).
pub type Alvo = Vec<(u8, Pauta)>;

/// Só as notas MIDI de um alvo.
pub fn notas(alvo: &[(u8, Pauta)]) -> Vec<u8> {
    alvo.iter().map(|(m, _)| *m).collect()
}

/// Resultado de uma pergunta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resultado {
    /// Certo dentro do limite de tempo.
    Acerto { ms: u64 },
    /// Certo, mas acima do limite: não conta para subir.
    Lento { ms: u64 },
    /// Tecla errada (a primeira que não fazia parte do alvo).
    Erro { tocada: u8 },
}

impl Resultado {
    pub fn conta(&self) -> bool {
        matches!(self, Resultado::Acerto { .. })
    }
}

/// Uma pergunta respondida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    pub alvo: Alvo,
    pub resultado: Resultado,
    /// Era uma repetição da fila de erros.
    pub repeticao: bool,
}

/// Fase da tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fase {
    /// Esperando o aluno começar.
    Parado,
    /// Nota à mostra, esperando a tecla.
    Pergunta { desde_ns: u64, tocadas: Vec<u8> },
    /// Acertou: verde por um instante.
    Acertou { ate_ns: u64 },
    /// Errou: mostra a tocada (vermelho), a certa, o nome e a tecla, por alguns segundos.
    Revelando { tocada: u8, ate_ns: u64 },
    /// Rodada terminada: resumo à mostra.
    Resumo,
}

/// De onde veio a nota tocada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entrada {
    /// Teclado MIDI de verdade.
    Midi,
    /// Teclado do notebook ou mouse no teclado da tela: vale treinar, não sobe nível.
    Simulada,
}

/// Resumo de uma rodada terminada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumo {
    pub acertos: usize,
    pub lentos: usize,
    pub erros: usize,
    pub aproveitamento: u32,
    pub media_ms: Option<u64>,
    /// Notas erradas na rodada (sem repetir), em ordem crescente.
    pub erradas: Vec<u8>,
    /// Liberou o nível seguinte (e passou a ele).
    pub subiu: bool,
    /// Teve nota pelo teclado do notebook ou mouse: rodada só de treino.
    pub simulada: bool,
}

/// Estado do treino de Leitura.
#[derive(Clone, Debug)]
pub struct EstadoLeitura {
    /// Índice em [`NIVEIS`] do nível escolhido.
    pub nivel: usize,
    /// Maior nível já liberado (o aluno pode escolher qualquer um; este só marca o progresso).
    pub liberado: usize,
    pub historico: Historico,
    /// Ver o mapa só de hoje (`true`) ou acumulado.
    pub mapa_de_hoje: bool,
    pub fase: Fase,
    pub alvo: Alvo,
    pub alvo_e_repeticao: bool,
    pub respostas: Vec<Resposta>,
    pub ultimo_resumo: Option<Resumo>,
    /// Fila de erros: (índice da pergunta em que volta, alvo).
    fila: Vec<(usize, Alvo)>,
    /// Aquecimento ainda por fazer nesta rodada.
    aquecimento: Vec<u8>,
    /// O aquecimento já foi feito desde que a tela abriu.
    aquecido: bool,
    simulada: bool,
    sorteio: Sorteio,
    /// Dia (AAAAMMDD) usado no histórico.
    pub hoje: u32,
    /// Texto do histórico em cache (o retrato do perfil é tirado a cada quadro).
    historico_texto: String,
}

impl Default for EstadoLeitura {
    fn default() -> Self {
        Self::novo(0x9E37_79B9_7F4A_7C15, 0)
    }
}

impl EstadoLeitura {
    pub fn novo(semente: u64, hoje: u32) -> Self {
        Self {
            nivel: 0,
            liberado: 0,
            historico: Historico::default(),
            mapa_de_hoje: true,
            fase: Fase::Parado,
            alvo: Vec::new(),
            alvo_e_repeticao: false,
            respostas: Vec::new(),
            ultimo_resumo: None,
            fila: Vec::new(),
            aquecimento: Vec::new(),
            aquecido: false,
            simulada: false,
            sorteio: Sorteio::novo(semente),
            hoje,
            historico_texto: String::new(),
        }
    }

    pub fn nivel_atual(&self) -> &'static Nivel {
        &NIVEIS[self.nivel.min(NIVEIS.len() - 1)]
    }

    pub fn rodando(&self) -> bool {
        !matches!(self.fase, Fase::Parado | Fase::Resumo)
    }

    /// Texto do histórico para o perfil (em cache).
    pub fn historico_texto(&self) -> &str {
        &self.historico_texto
    }

    /// Troca o histórico (vindo do perfil).
    pub fn definir_historico(&mut self, h: Historico) {
        self.historico = h;
        self.historico_texto = self.historico.texto();
    }

    /// Escolhe outro nível (para a rodada em andamento).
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
        self.proxima(agora, teclado);
    }

    /// As notas do nível mais erradas antes de hoje (no máximo [`AQUECIMENTO`]).
    fn notas_de_aquecimento(&self, teclado: &RangeInclusive<u8>) -> Vec<u8> {
        let n = self.nivel_atual();
        if n.claves == Claves::DuasMaos {
            return Vec::new();
        }
        let (sol, fa) = notas_do_nivel(n, teclado);
        let antes = self.historico.antes_de(self.hoje);
        let mut erradas: Vec<(u8, f32, u32)> = sol
            .iter()
            .chain(&fa)
            .filter_map(|m| {
                antes
                    .get(m)
                    .filter(|c| c.erros > 0)
                    .map(|c| (*m, c.taxa_de_erro(), c.erros))
            })
            .collect();
        erradas.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        // A primeira vai por último: `proxima` tira do fim.
        let mut r: Vec<u8> = erradas.into_iter().take(AQUECIMENTO).map(|e| e.0).collect();
        r.reverse();
        r
    }

    /// Sorteia (ou tira da fila) a próxima pergunta, ou termina a rodada.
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
            let pauta = match self.nivel_atual().claves {
                Claves::Sol => Pauta::Sol,
                Claves::Fa => Pauta::Fa,
                Claves::Alternadas | Claves::DuasMaos => Pauta::de(m),
            };
            self.alvo = vec![(m, pauta)];
            self.alvo_e_repeticao = false;
        } else {
            self.alvo = self.sortear(teclado, &anterior);
            self.alvo_e_repeticao = false;
        }
        if self.alvo.is_empty() {
            // Nenhuma nota do nível cabe no teclado: não há o que perguntar.
            self.fase = Fase::Parado;
            return;
        }
        self.fase = Fase::Pergunta {
            desde_ns: agora,
            tocadas: Vec::new(),
        };
    }

    fn sortear(&mut self, teclado: &RangeInclusive<u8>, anterior: &[(u8, Pauta)]) -> Alvo {
        let n = *self.nivel_atual();
        let (sol, fa) = notas_do_nivel(&n, teclado);
        let stats = self.historico.por_nota(None);
        let peso_de = |m: u8| peso(stats.get(&m), n.limite_ms);
        let evitar = |p: Pauta| anterior.iter().find(|(_, q)| *q == p).map(|(m, _)| *m);
        let em = |m: Option<u8>, p: Pauta| m.map(|m| (m, p));
        match n.claves {
            Claves::Sol => em(
                self.sorteio.com_peso(&sol, peso_de, evitar(Pauta::Sol)),
                Pauta::Sol,
            )
            .into_iter()
            .collect(),
            Claves::Fa => em(
                self.sorteio.com_peso(&fa, peso_de, evitar(Pauta::Fa)),
                Pauta::Fa,
            )
            .into_iter()
            .collect(),
            Claves::Alternadas => {
                let (lado, pauta) = if sol.is_empty() {
                    (&fa, Pauta::Fa)
                } else if fa.is_empty() || self.sorteio.ate(2) == 0 {
                    (&sol, Pauta::Sol)
                } else {
                    (&fa, Pauta::Fa)
                };
                let ant = anterior.first().map(|(m, _)| *m);
                em(self.sorteio.com_peso(lado, peso_de, ant), pauta)
                    .into_iter()
                    .collect()
            }
            Claves::DuasMaos => {
                // Na mão esquerda só abaixo do Dó central e na direita a partir dele: as duas
                // notas nunca coincidem.
                let fa: Vec<u8> = fa.into_iter().filter(|m| *m < 60).collect();
                let a = em(
                    self.sorteio.com_peso(&fa, peso_de, evitar(Pauta::Fa)),
                    Pauta::Fa,
                );
                let b = em(
                    self.sorteio.com_peso(&sol, peso_de, evitar(Pauta::Sol)),
                    Pauta::Sol,
                );
                a.into_iter().chain(b).collect()
            }
        }
    }

    /// Uma tecla foi apertada.
    pub fn nota(&mut self, m: u8, agora: u64, entrada: Entrada) {
        let Fase::Pergunta { desde_ns, tocadas } = &mut self.fase else {
            return;
        };
        let desde = *desde_ns;
        if entrada == Entrada::Simulada {
            self.simulada = true;
        }
        if self.alvo.iter().any(|(a, _)| *a == m) {
            if !tocadas.contains(&m) {
                tocadas.push(m);
            }
            if self.alvo.iter().all(|(a, _)| tocadas.contains(a)) {
                let ms = agora.saturating_sub(desde) / 1_000_000;
                let limite = u64::from(self.nivel_atual().limite_ms);
                let resultado = if ms <= limite {
                    Resultado::Acerto { ms }
                } else {
                    Resultado::Lento { ms }
                };
                self.responder(resultado, entrada);
                self.fase = Fase::Acertou {
                    ate_ns: agora + PAUSA_ACERTO_NS,
                };
            }
        } else {
            self.responder(Resultado::Erro { tocada: m }, entrada);
            let i = self.respostas.len();
            // Volta depois de 2 ou 3 outras.
            let volta = i + 2 + self.sorteio.ate(2);
            self.fila.push((volta, self.alvo.clone()));
            self.fase = Fase::Revelando {
                tocada: m,
                ate_ns: agora + REVELACAO_NS,
            };
        }
    }

    fn responder(&mut self, resultado: Resultado, entrada: Entrada) {
        if entrada == Entrada::Midi && !self.simulada {
            for &(m, _) in &self.alvo {
                self.historico.registrar(self.hoje, m, |c| {
                    c.tentativas += 1;
                    match &resultado {
                        Resultado::Acerto { ms } => c.soma_ms += ms,
                        Resultado::Lento { ms } => {
                            c.soma_ms += ms;
                            c.lentos += 1;
                        }
                        Resultado::Erro { .. } => c.erros += 1,
                    }
                });
            }
            self.historico_texto = self.historico.texto();
        }
        self.respostas.push(Resposta {
            alvo: self.alvo.clone(),
            resultado,
            repeticao: self.alvo_e_repeticao,
        });
    }

    /// Avança o tempo: passa da revelação ou do acerto à próxima pergunta.
    pub fn atualizar(&mut self, agora: u64, teclado: &RangeInclusive<u8>) {
        match self.fase {
            Fase::Acertou { ate_ns } | Fase::Revelando { ate_ns, .. } if agora >= ate_ns => {
                self.proxima(agora, teclado);
            }
            _ => {}
        }
    }

    /// Pula a revelação (o aluno já viu).
    pub fn continuar(&mut self, agora: u64, teclado: &RangeInclusive<u8>) {
        if matches!(self.fase, Fase::Revelando { .. } | Fase::Acertou { .. }) {
            self.proxima(agora, teclado);
        }
    }

    fn terminar(&mut self) {
        let acertos = self
            .respostas
            .iter()
            .filter(|r| r.resultado.conta())
            .count();
        let lentos = self
            .respostas
            .iter()
            .filter(|r| matches!(r.resultado, Resultado::Lento { .. }))
            .count();
        let erros = self
            .respostas
            .iter()
            .filter(|r| matches!(r.resultado, Resultado::Erro { .. }))
            .count();
        let tempos: Vec<u64> = self
            .respostas
            .iter()
            .filter_map(|r| match r.resultado {
                Resultado::Acerto { ms } | Resultado::Lento { ms } => Some(ms),
                Resultado::Erro { .. } => None,
            })
            .collect();
        let media_ms =
            (!tempos.is_empty()).then(|| tempos.iter().sum::<u64>() / tempos.len() as u64);
        let total = self.respostas.len().max(1);
        let aproveitamento = (acertos * 100 / total) as u32;
        let mut erradas: Vec<u8> = self
            .respostas
            .iter()
            .filter(|r| matches!(r.resultado, Resultado::Erro { .. }))
            .flat_map(|r| r.alvo.iter().map(|(m, _)| *m))
            .collect::<HashSet<u8>>()
            .into_iter()
            .collect();
        erradas.sort_unstable();
        let subiu = !self.simulada
            && aproveitamento >= APROVEITAMENTO_PARA_SUBIR
            && self.nivel + 1 < NIVEIS.len();
        if subiu {
            self.nivel += 1;
            self.liberado = self.liberado.max(self.nivel);
        }
        self.ultimo_resumo = Some(Resumo {
            acertos,
            lentos,
            erros,
            aproveitamento,
            media_ms,
            erradas,
            subiu,
            simulada: self.simulada,
        });
        self.fase = Fase::Resumo;
        self.alvo.clear();
        self.fila.clear();
    }
}

/// Dia local de hoje (AAAAMMDD), pelo `date` do sistema; sem ele, o dia em UTC.
pub fn dia_de_hoje() -> u32 {
    if let Ok(saida) = std::process::Command::new("date").arg("+%Y%m%d").output()
        && let Ok(t) = String::from_utf8(saida.stdout)
        && let Ok(d) = t.trim().parse::<u32>()
    {
        return d;
    }
    let segundos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    dia_civil(segundos / 86_400)
}

/// AAAAMMDD de um dia contado desde 1970-01-01 (algoritmo de Howard Hinnant).
fn dia_civil(dias: u64) -> u32 {
    let z = dias as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y * 10_000 + m * 100 + d) as u32
}

#[cfg(test)]
mod testes {
    use super::*;

    const TECLADO: RangeInclusive<u8> = 36..=96;
    const MS: u64 = 1_000_000;

    fn estado() -> EstadoLeitura {
        EstadoLeitura::novo(42, 20261208)
    }

    #[test]
    fn diatonica_e_naturais() {
        assert_eq!(diatonica(60), Some(35));
        assert_eq!(diatonica(62), Some(36));
        assert_eq!(diatonica(61), None);
        assert!(natural(64) && !natural(66));
    }

    #[test]
    fn primeiro_nivel_so_tem_as_ancoras_da_clave_de_sol() {
        let (sol, fa) = notas_do_nivel(&NIVEIS[0], &TECLADO);
        assert_eq!(sol, vec![60, 67, 72, 84]);
        assert!(fa.is_empty());
        let (sol, _) = notas_do_nivel(&NIVEIS[1], &TECLADO);
        assert_eq!(sol, vec![59, 60, 62, 65, 67, 69, 71, 72, 74, 83, 84]);
        let (_, fa) = notas_do_nivel(&NIVEIS[4], &TECLADO);
        assert_eq!(fa, vec![36, 48, 53, 60]);
    }

    #[test]
    fn niveis_crescem_e_so_tem_naturais_na_faixa() {
        for clave in [0, 4] {
            let mut anterior = 0;
            for (i, nivel) in NIVEIS.iter().enumerate().skip(clave).take(4) {
                let (sol, fa) = notas_do_nivel(nivel, &TECLADO);
                let todas: Vec<u8> = sol.iter().chain(&fa).copied().collect();
                assert!(todas.len() > anterior, "nível {i} cresce");
                assert!(todas.iter().all(|m| natural(*m)));
                anterior = todas.len();
            }
        }
        let (sol, fa) = notas_do_nivel(&NIVEIS[3], &TECLADO);
        assert_eq!(
            (sol.first(), sol.last(), fa.len()),
            (Some(&57), Some(&84), 0)
        );
        let (_, fa) = notas_do_nivel(&NIVEIS[7], &TECLADO);
        assert_eq!((fa.first(), fa.last()), (Some(&36), Some(&64)));
    }

    #[test]
    fn faixa_do_teclado_corta_as_notas() {
        let (sol, _) = notas_do_nivel(&NIVEIS[3], &(48..=79));
        assert_eq!(sol.last(), Some(&79));
        assert!(!sol.contains(&84));
    }

    #[test]
    fn acerto_rapido_conta_e_lento_nao() {
        let mut e = estado();
        e.comecar(0, &TECLADO, 20261208);
        let alvo = e.alvo[0].0;
        e.nota(alvo, 800 * MS, Entrada::Midi);
        assert_eq!(e.respostas[0].resultado, Resultado::Acerto { ms: 800 });
        assert!(matches!(e.fase, Fase::Acertou { .. }));
        e.atualizar(800 * MS + PAUSA_ACERTO_NS, &TECLADO);
        let alvo = e.alvo[0].0;
        let desde = match e.fase {
            Fase::Pergunta { desde_ns, .. } => desde_ns,
            _ => panic!("devia perguntar"),
        };
        e.nota(alvo, desde + 3500 * MS, Entrada::Midi);
        assert_eq!(e.respostas[1].resultado, Resultado::Lento { ms: 3500 });
    }

    #[test]
    fn oitava_errada_e_erro_e_a_nota_volta_depois_de_2_ou_3() {
        let mut e = estado();
        e.comecar(0, &TECLADO, 20261208);
        let alvo = e.alvo.clone();
        let certa = alvo[0].0;
        e.nota(certa + 12, 500 * MS, Entrada::Midi);
        assert_eq!(
            e.respostas[0].resultado,
            Resultado::Erro { tocada: certa + 12 }
        );
        assert!(matches!(e.fase, Fase::Revelando { .. }));
        // Teclas durante a revelação não contam.
        e.nota(certa, 600 * MS, Entrada::Midi);
        assert_eq!(e.respostas.len(), 1);
        let mut t = 500 * MS + REVELACAO_NS;
        e.atualizar(t, &TECLADO);
        let mut voltou_em = None;
        for i in 1..6 {
            if e.alvo_e_repeticao {
                voltou_em = Some(i);
                assert_eq!(e.alvo, alvo);
                break;
            }
            let a = e.alvo[0].0;
            t += 100 * MS;
            e.nota(a, t, Entrada::Midi);
            t += PAUSA_ACERTO_NS;
            e.atualizar(t, &TECLADO);
        }
        let v = voltou_em.expect("a nota errada volta");
        assert!(
            (3..=4).contains(&v),
            "voltou na pergunta {v}: depois de 2 ou 3 outras"
        );
    }

    fn responder_rodada(e: &mut EstadoLeitura, acertar: usize, entrada: Entrada) {
        let mut t = 0;
        e.comecar(t, &TECLADO, 20261208);
        let mut i = 0;
        while e.rodando() {
            let alvo = notas(&e.alvo);
            t += 10 * MS;
            if i < acertar {
                for m in &alvo {
                    e.nota(*m, t + 200 * MS, entrada);
                }
            } else {
                e.nota(alvo[0] + 1, t + 200 * MS, entrada);
            }
            t += REVELACAO_NS + 300 * MS;
            e.atualizar(t, &TECLADO);
            i += 1;
        }
    }

    #[test]
    fn noventa_por_cento_sobe_de_nivel() {
        let mut e = estado();
        responder_rodada(&mut e, 18, Entrada::Midi);
        let r = e.ultimo_resumo.clone().expect("resumo");
        assert_eq!(e.respostas.len(), ITENS_POR_RODADA);
        assert_eq!((r.acertos, r.erros, r.aproveitamento), (18, 2, 90));
        assert!(r.subiu);
        assert_eq!((e.nivel, e.liberado), (1, 1));
    }

    #[test]
    fn menos_de_noventa_nao_sobe() {
        let mut e = estado();
        responder_rodada(&mut e, 17, Entrada::Midi);
        assert!(!e.ultimo_resumo.expect("resumo").subiu);
        assert_eq!(e.nivel, 0);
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
        let mut e = estado();
        responder_rodada(&mut e, 20, Entrada::Simulada);
        let r = e.ultimo_resumo.clone().expect("resumo");
        assert!(r.simulada && !r.subiu);
        assert!(e.historico.dias.is_empty());
    }

    #[test]
    fn duas_maos_exige_as_duas_notas() {
        let mut e = estado();
        e.escolher_nivel(11);
        e.comecar(0, &TECLADO, 20261208);
        let pautas: Vec<Pauta> = e.alvo.iter().map(|(_, p)| *p).collect();
        let alvo = notas(&e.alvo);
        assert_eq!(alvo.len(), 2);
        assert_eq!(pautas, vec![Pauta::Fa, Pauta::Sol]);
        assert!(alvo[0] < 60 && alvo[1] >= 60);
        e.nota(alvo[1], 100 * MS, Entrada::Midi);
        assert!(e.respostas.is_empty(), "uma só ainda não responde");
        e.nota(alvo[0], 300 * MS, Entrada::Midi);
        assert_eq!(e.respostas[0].resultado, Resultado::Acerto { ms: 300 });
    }

    #[test]
    fn aquecimento_comeca_pelas_mais_erradas_de_antes() {
        let mut e = estado();
        let mut h = Historico::default();
        h.registrar(20261207, 67, |c| {
            c.tentativas = 4;
            c.erros = 3;
        });
        h.registrar(20261207, 72, |c| {
            c.tentativas = 4;
            c.erros = 1;
        });
        // Erros de hoje não entram no aquecimento.
        h.registrar(20261208, 84, |c| {
            c.tentativas = 1;
            c.erros = 1;
        });
        e.definir_historico(h);
        e.comecar(0, &TECLADO, 20261208);
        assert_eq!(e.alvo, vec![(67, Pauta::Sol)]);
        e.nota(67, 100 * MS, Entrada::Midi);
        e.atualizar(100 * MS + PAUSA_ACERTO_NS, &TECLADO);
        assert_eq!(e.alvo, vec![(72, Pauta::Sol)]);
    }

    #[test]
    fn historico_vai_e_volta_pelo_texto() {
        let mut h = Historico::default();
        h.registrar(20261207, 60, |c| {
            c.tentativas = 3;
            c.erros = 1;
            c.soma_ms = 2400;
        });
        h.registrar(20261208, 48, |c| c.tentativas = 1);
        let t = h.texto();
        assert_eq!(Historico::de_texto(&t), h);
        assert_eq!(
            Historico::de_texto("lixo;2026/x:1;20261208/60:1:9:0:0"),
            Historico::default()
        );
    }

    #[test]
    fn sorteio_prefere_as_notas_erradas() {
        let mut e = estado();
        let mut h = Historico::default();
        h.registrar(20261207, 67, |c| {
            c.tentativas = 10;
            c.erros = 10;
        });
        for m in [60, 72, 84] {
            h.registrar(20261207, m, |c| c.tentativas = 10);
        }
        e.definir_historico(h);
        e.aquecido = true;
        let mut sol = 0;
        for _ in 0..200 {
            let a = e.sortear(&TECLADO, &[]);
            if a == vec![(67, Pauta::Sol)] {
                sol += 1;
            }
        }
        assert!(sol > 80, "Sol saiu {sol} de 200 vezes");
    }

    #[test]
    fn dia_civil_conhecido() {
        assert_eq!(dia_civil(0), 19700101);
        assert_eq!(dia_civil(20_795), 20261208);
    }
}
