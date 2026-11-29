//! "Professor fala" por Aula (por Lição, no Curso de fábrica), gravado no perfil ativo.
//!
//! - **Valor inicial**: DESLIGADO se a Aula tem o vídeo do próprio tutor (a voz sintética
//!   repetiria quem já está falando no vídeo); LIGADO se não tem ([`valor_inicial`]).
//! - **A escolha do aluno fica salva por Aula**: cada Curso tem a sua seção no perfil
//!   ([`crate::perfis::secoes::professor_fala`]), com uma linha `<lição>=0|1` por Aula escolhida.
//!   Aula sem linha vale o valor inicial.
//!
//! Só lógica de texto, sem janela e sem banco: o app lê e grava a seção pelo mecanismo de
//! preferências por perfil (`perfis.rs`).

use std::collections::BTreeMap;

/// O que vale numa Aula em que o aluno ainda não escolheu: ligado só se ela não tem o vídeo do
/// tutor.
pub const fn valor_inicial(tem_video_do_tutor: bool) -> bool {
    !tem_video_do_tutor
}

/// As escolhas do aluno num Curso: Aula (ou Lição) → "Professor fala".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FalaPorAula(BTreeMap<String, bool>);

impl FalaPorAula {
    /// Lê o texto da seção; linhas malformadas ou de valor desconhecido são ignoradas.
    pub fn de_texto(texto: &str) -> Self {
        let mut mapa = BTreeMap::new();
        for linha in texto.lines() {
            let linha = linha.trim();
            if linha.starts_with('#') {
                continue;
            }
            let Some((licao, valor)) = linha.rsplit_once('=') else {
                continue;
            };
            let licao = licao.trim();
            let valor = match valor.trim() {
                "1" => true,
                "0" => false,
                _ => continue,
            };
            if !licao.is_empty() {
                mapa.insert(licao.to_owned(), valor);
            }
        }
        Self(mapa)
    }

    /// O texto da seção, em ordem de Aula (estável entre gravações).
    pub fn para_texto(&self) -> String {
        let mut t = String::new();
        for (licao, ligado) in &self.0 {
            t.push_str(licao);
            t.push('=');
            t.push(if *ligado { '1' } else { '0' });
            t.push('\n');
        }
        t
    }

    /// A escolha do aluno nesta Aula, se ele já escolheu.
    pub fn escolhido(&self, licao: &str) -> Option<bool> {
        self.0.get(licao).copied()
    }

    /// O valor que vale agora: a escolha do aluno ou, sem ela, o inicial.
    pub fn valor(&self, licao: &str, tem_video_do_tutor: bool) -> bool {
        self.escolhido(licao)
            .unwrap_or_else(|| valor_inicial(tem_video_do_tutor))
    }

    /// Guarda a escolha do aluno. Devolve `true` se o texto da seção mudou.
    pub fn definir(&mut self, licao: &str, ligado: bool) -> bool {
        self.0.insert(licao.to_owned(), ligado) != Some(ligado)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valor_inicial_e_desligado_com_video_do_tutor_e_ligado_sem() {
        assert!(!valor_inicial(true));
        assert!(valor_inicial(false));
        let vazio = FalaPorAula::default();
        assert!(!vazio.valor("a14", true));
        assert!(vazio.valor("a14", false));
        assert_eq!(vazio.escolhido("a14"), None);
    }

    #[test]
    fn a_escolha_do_aluno_vence_o_valor_inicial_so_naquela_aula() {
        let mut f = FalaPorAula::default();
        assert!(f.definir("a14", true), "mudou");
        assert!(f.valor("a14", true), "ligou numa Aula com vídeo");
        assert!(!f.valor("a15", true), "as outras seguem o inicial");
        assert!(f.definir("a12", false));
        assert!(!f.valor("a12", false), "desligou numa Aula sem vídeo");
        assert!(!f.definir("a12", false), "o mesmo valor não muda nada");
    }

    #[test]
    fn texto_ida_e_volta_em_ordem_estavel() {
        let mut f = FalaPorAula::default();
        f.definir("s03-a14", true);
        f.definir("s03-a12", false);
        let t = f.para_texto();
        assert_eq!(t, "s03-a12=0\ns03-a14=1\n");
        assert_eq!(FalaPorAula::de_texto(&t), f);
        assert_eq!(FalaPorAula::de_texto(&t).para_texto(), t);
    }

    #[test]
    fn texto_estragado_cai_no_valor_inicial() {
        let f = FalaPorAula::de_texto("# lixo\nsem-igual\n=1\nx=talvez\nok=1\n\nvazio=\n");
        assert_eq!(f.escolhido("ok"), Some(true));
        assert_eq!(f.escolhido("x"), None);
        assert_eq!(f.escolhido("vazio"), None);
        assert_eq!(f.0.len(), 1);
        assert_eq!(FalaPorAula::de_texto(""), FalaPorAula::default());
    }

    #[test]
    fn id_de_licao_de_fabrica_com_barra_funciona() {
        let mut f = FalaPorAula::default();
        f.definir("primeiros-passos", false);
        let de_volta = FalaPorAula::de_texto(&f.para_texto());
        assert_eq!(de_volta.escolhido("primeiros-passos"), Some(false));
    }
}
