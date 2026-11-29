//! **Aula vista** (CONTEXT.md): quanto do vídeo da Aula o aluno de fato assistiu, sem janela.
//!
//! - O tempo só soma enquanto o vídeo **toca**: cada amostra da posição vira um acréscimo
//!   ([`Cronometro::passo`]), e salto (busca, pulo) ou pausa não contam: acréscimo fora de
//!   `0 < d <= LIMITE_SALTO_S` é descartado.
//! - O vídeo está **visto** com [`FRACAO_VISTA`] (90%) da duração acumulada.
//! - O aluno pode **marcar** ou **desmarcar** à mão; a marca vale sobre o vídeo.
//! - A Aula aparece vista quando (vídeo visto OU marcada) E todos os seus Exercícios estão
//!   concluídos; "Desmarcar" força não vista. A Seção, quando todas as suas Aulas estão vistas.
//!
//! Persistência por Curso, no perfil: a seção [`crate::perfis::secoes::aulas_vistas`], com uma
//! linha `<lição>=<segundos>,<duração>,<m|d|->` por Aula (`m` marcada, `d` desmarcada).

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Maior acréscimo de posição entre duas amostras que ainda conta como reprodução contínua.
pub const LIMITE_SALTO_S: f64 = 2.0;
/// Fração da duração que torna o vídeo visto.
pub const FRACAO_VISTA: f64 = 0.9;
/// Marca que antecede o rótulo da Aula e da Seção vistas.
pub const MARCA_VISTA: &str = "✅";

/// A escolha manual do aluno.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marca {
    Marcada,
    Desmarcada,
}

/// O que o menu de contexto da Aula oferece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcaoDoMenu {
    MarcarComoVista,
    Desmarcar,
}

impl AcaoDoMenu {
    pub const fn rotulo(self) -> &'static str {
        match self {
            Self::MarcarComoVista => "Marcar como vista",
            Self::Desmarcar => "Desmarcar",
        }
    }

    pub const fn marca(self) -> Marca {
        match self {
            Self::MarcarComoVista => Marca::Marcada,
            Self::Desmarcar => Marca::Desmarcada,
        }
    }
}

/// As ações do menu e se cada uma está habilitada: repetir a marca que já vale não faz sentido.
pub fn acoes_do_menu(marca: Option<Marca>) -> [(AcaoDoMenu, bool); 2] {
    [
        (AcaoDoMenu::MarcarComoVista, marca != Some(Marca::Marcada)),
        (AcaoDoMenu::Desmarcar, marca != Some(Marca::Desmarcada)),
    ]
}

/// O que se sabe de uma Aula.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Registro {
    pub segundos: f64,
    pub duracao_s: f64,
    pub marca: Option<Marca>,
}

impl Registro {
    /// Acumulou [`FRACAO_VISTA`] da duração (duração desconhecida nunca vale).
    pub fn video_visto(&self) -> bool {
        self.duracao_s > 0.0 && self.segundos >= self.duracao_s * FRACAO_VISTA
    }
}

/// Converte amostras da posição do vídeo em tempo realmente assistido.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cronometro {
    anterior: Option<f64>,
}

impl Cronometro {
    /// Nova amostra: devolve os segundos a somar. Só conta se estava tocando na amostra
    /// anterior e na atual, e o avanço é positivo e de até [`LIMITE_SALTO_S`].
    pub fn passo(&mut self, posicao_s: f64, tocando: bool) -> f64 {
        let anterior = self.anterior.replace(posicao_s);
        if !tocando {
            return 0.0;
        }
        match anterior {
            Some(a) if (0.0..=LIMITE_SALTO_S).contains(&(posicao_s - a)) && posicao_s > a => {
                posicao_s - a
            }
            _ => 0.0,
        }
    }

    /// Esquece a amostra anterior (outra Aula, ou vídeo fechado).
    pub fn zerar(&mut self) {
        self.anterior = None;
    }

    /// Amostra pausada: não soma e deixa a posição como referência.
    pub fn pausar(&mut self, posicao_s: f64) {
        self.anterior = Some(posicao_s);
    }
}

/// O registro de todas as Aulas de um Curso, no perfil.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AulasVistas(BTreeMap<String, Registro>);

impl AulasVistas {
    pub fn de_texto(texto: &str) -> Self {
        let mut mapa = BTreeMap::new();
        for linha in texto.lines() {
            let linha = linha.trim();
            if linha.starts_with('#') {
                continue;
            }
            let Some((licao, resto)) = linha.rsplit_once('=') else {
                continue;
            };
            let licao = licao.trim();
            let mut partes = resto.split(',');
            let (Some(s), Some(d), Some(m), None) =
                (partes.next(), partes.next(), partes.next(), partes.next())
            else {
                continue;
            };
            let (Ok(segundos), Ok(duracao_s)) = (s.trim().parse::<f64>(), d.trim().parse::<f64>())
            else {
                continue;
            };
            if licao.is_empty()
                || !segundos.is_finite()
                || !duracao_s.is_finite()
                || segundos < 0.0
                || duracao_s < 0.0
            {
                continue;
            }
            let marca = match m.trim() {
                "m" => Some(Marca::Marcada),
                "d" => Some(Marca::Desmarcada),
                "-" => None,
                _ => continue,
            };
            mapa.insert(
                licao.to_owned(),
                Registro {
                    segundos,
                    duracao_s,
                    marca,
                },
            );
        }
        Self(mapa)
    }

    pub fn para_texto(&self) -> String {
        let mut t = String::new();
        for (licao, r) in &self.0 {
            let m = match r.marca {
                Some(Marca::Marcada) => 'm',
                Some(Marca::Desmarcada) => 'd',
                None => '-',
            };
            let _ = writeln!(t, "{licao}={:.1},{:.1},{m}", r.segundos, r.duracao_s);
        }
        t
    }

    pub fn registro(&self, licao: &str) -> Registro {
        self.0.get(licao).copied().unwrap_or_default()
    }

    pub fn marca(&self, licao: &str) -> Option<Marca> {
        self.registro(licao).marca
    }

    /// Soma `delta_s` de reprodução (limitado à duração). Devolve `true` se algo mudou.
    pub fn acrescentar(&mut self, licao: &str, delta_s: f64, duracao_s: f64) -> bool {
        if delta_s <= 0.0 && self.0.get(licao).is_some_and(|r| r.duracao_s == duracao_s) {
            return false;
        }
        let r = self.0.entry(licao.to_owned()).or_default();
        if duracao_s > 0.0 {
            r.duracao_s = duracao_s;
        }
        let teto = if r.duracao_s > 0.0 {
            r.duracao_s
        } else {
            f64::MAX
        };
        r.segundos = (r.segundos + delta_s.max(0.0)).min(teto);
        true
    }

    /// Define a marca manual. Devolve `true` se mudou.
    pub fn definir_marca(&mut self, licao: &str, marca: Option<Marca>) -> bool {
        if self.marca(licao) == marca {
            return false;
        }
        self.0.entry(licao.to_owned()).or_default().marca = marca;
        true
    }

    /// A Aula aparece vista: (vídeo visto OU marcada) E nenhum Exercício pendente; desmarcada
    /// nunca.
    pub fn aula_vista(&self, licao: &str, exercicios_pendentes: usize) -> bool {
        let r = self.registro(licao);
        let assistida = match r.marca {
            Some(Marca::Desmarcada) => return false,
            Some(Marca::Marcada) => true,
            None => r.video_visto(),
        };
        assistida && exercicios_pendentes == 0
    }
}

/// A Seção aparece vista quando tem Aulas e todas estão vistas.
pub fn secao_vista(aulas: impl IntoIterator<Item = bool>) -> bool {
    let mut qualquer = false;
    for v in aulas {
        if !v {
            return false;
        }
        qualquer = true;
    }
    qualquer
}

/// O rótulo com a marca de vista na frente, se for o caso.
pub fn rotulo_com_marca(rotulo: String, vista: bool) -> String {
    if vista {
        format!("{MARCA_VISTA} {rotulo}")
    } else {
        rotulo
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cronometro_soma_so_reproducao_continua() {
        let mut c = Cronometro::default();
        assert_eq!(c.passo(10.0, true), 0.0, "sem amostra anterior");
        assert!((c.passo(10.5, true) - 0.5).abs() < 1e-9);
        assert_eq!(c.passo(60.0, true), 0.0, "busca para frente não conta");
        assert_eq!(c.passo(5.0, true), 0.0, "busca para trás não conta");
        assert!(
            (c.passo(6.0, true) - 1.0).abs() < 1e-9,
            "retoma depois do salto"
        );
        assert_eq!(c.passo(6.5, false), 0.0, "pausado não conta");
        assert_eq!(c.passo(7.0, true), 0.5, "depois da pausa soma só o avanço");
        assert_eq!(c.passo(9.0, true), 2.0, "limite incluso");
        assert_eq!(c.passo(11.5, true), 0.0, "acima do limite");
        c.zerar();
        assert_eq!(c.passo(12.0, true), 0.0);
    }

    #[test]
    fn video_visto_com_noventa_por_cento() {
        let mut a = AulasVistas::default();
        assert!(!a.registro("a1").video_visto(), "sem duração nunca");
        a.acrescentar("a1", 89.0, 100.0);
        assert!(!a.registro("a1").video_visto());
        a.acrescentar("a1", 1.0, 100.0);
        assert!(a.registro("a1").video_visto());
        a.acrescentar("a1", 500.0, 100.0);
        assert_eq!(a.registro("a1").segundos, 100.0, "limitado à duração");
    }

    #[test]
    fn regras_da_aula_vista() {
        let mut a = AulasVistas::default();
        assert!(!a.aula_vista("a1", 0), "nada assistido");
        a.acrescentar("a1", 95.0, 100.0);
        assert!(a.aula_vista("a1", 0));
        assert!(!a.aula_vista("a1", 2), "faltam Exercícios");
        a.definir_marca("a1", Some(Marca::Desmarcada));
        assert!(!a.aula_vista("a1", 0), "desmarcar força não vista");
        a.definir_marca("a2", Some(Marca::Marcada));
        assert!(a.aula_vista("a2", 0), "marcada sem assistir");
        assert!(
            !a.aula_vista("a2", 1),
            "marcada, mas com Exercício pendente"
        );
        assert!(!a.definir_marca("a2", Some(Marca::Marcada)));
    }

    #[test]
    fn secao_vista_exige_todas_e_ao_menos_uma() {
        assert!(secao_vista([true, true]));
        assert!(!secao_vista([true, false]));
        assert!(!secao_vista([]));
    }

    #[test]
    fn menu_habilita_conforme_a_marca() {
        let [(m, hm), (d, hd)] = acoes_do_menu(None);
        assert_eq!((m.rotulo(), hm), ("Marcar como vista", true));
        assert_eq!((d.rotulo(), hd), ("Desmarcar", true));
        assert_eq!(m.marca(), Marca::Marcada);
        assert!(!acoes_do_menu(Some(Marca::Marcada))[0].1);
        assert!(!acoes_do_menu(Some(Marca::Desmarcada))[1].1);
    }

    #[test]
    fn rotulo_ganha_a_marca() {
        assert_eq!(rotulo_com_marca("Aula 1".into(), true), "✅ Aula 1");
        assert_eq!(rotulo_com_marca("Aula 1".into(), false), "Aula 1");
    }

    #[test]
    fn texto_ida_e_volta_e_lixo_ignorado() {
        let mut a = AulasVistas::default();
        a.acrescentar("s1-a2", 12.34, 100.0);
        a.definir_marca("s1-a1", Some(Marca::Marcada));
        a.definir_marca("s1-a3", Some(Marca::Desmarcada));
        let t = a.para_texto();
        assert_eq!(t, "s1-a1=0.0,0.0,m\ns1-a2=12.3,100.0,-\ns1-a3=0.0,0.0,d\n");
        assert_eq!(AulasVistas::de_texto(&t).para_texto(), t);
        let l =
            AulasVistas::de_texto("# x\nsem\n=1,1,-\na=x,1,-\nb=1,1,z\nc=-1,1,-\nd=1,2\ne=1,2,m\n");
        assert_eq!(l.0.len(), 1);
        assert_eq!(l.marca("e"), Some(Marca::Marcada));
    }
}
