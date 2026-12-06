//! Cores de **interface** do Piano Tutor, sempre por token do Design System da Bancada
//! ([`EstiloDs`]): nada de `Color32` literal fora daqui (Bancada 2.0, ADR-0019).
//!
//! Cada função nomeia um papel (sucesso, aviso, perigo…) e devolve a cor do tema em vigor. Nos
//! Temas de compatibilidade do Piano a casca resolve o token pelo nome legado equivalente, então
//! Grafite e os outros sete continuam com as cores que já tinham.
//!
//! Cores de **conteúdo** (teclas do teclado, partitura, abertura) não passam por aqui: ficam nos
//! próprios módulos, documentadas, e preferem `chart-*`/`color-canvas` quando o tema os tem.

use bancada_casca::componentes::EstiloDs;
use bancada_casca::egui::{Color32, Context};

/// A cor de um token semântico ou de componente do tema em vigor.
#[must_use]
pub fn token(ctx: &Context, nome: &str) -> Color32 {
    EstiloDs::do_contexto(ctx).cor(nome)
}

/// Acerto, conectado, pronto.
#[must_use]
pub fn sucesso(ctx: &Context) -> Color32 {
    token(ctx, "color-success")
}

/// Atenção: esperando, âncora, aviso.
#[must_use]
pub fn aviso(ctx: &Context) -> Color32 {
    token(ctx, "color-warning")
}

/// Erro, nota errada, cursor de tempo.
#[must_use]
pub fn perigo(ctx: &Context) -> Color32 {
    token(ctx, "color-danger")
}

/// Informação, origem do revisor, trecho em foco.
#[must_use]
pub fn info(ctx: &Context) -> Color32 {
    token(ctx, "color-info")
}

/// Pendente ou em andamento (gravação em espera).
#[must_use]
pub fn pendente(ctx: &Context) -> Color32 {
    token(ctx, "color-pending")
}

/// Fundo sutil de informação (faixa de região selecionada).
#[must_use]
pub fn info_sutil(ctx: &Context) -> Color32 {
    token(ctx, "color-info-subtle")
}

/// Fundo sutil de aviso.
#[must_use]
pub fn aviso_sutil(ctx: &Context) -> Color32 {
    token(ctx, "color-warning-subtle")
}

/// Destaque de ação primária (trecho atual).
#[must_use]
pub fn destaque(ctx: &Context) -> Color32 {
    token(ctx, "color-action-primary-bg")
}

/// Texto principal.
#[must_use]
pub fn texto(ctx: &Context) -> Color32 {
    token(ctx, "color-text-primary")
}

/// Texto secundário (marcas, rótulos menores).
#[must_use]
pub fn texto_suave(ctx: &Context) -> Color32 {
    token(ctx, "color-text-secondary")
}

/// Texto desabilitado ou item inativo.
#[must_use]
pub fn texto_desabilitado(ctx: &Context) -> Color32 {
    token(ctx, "color-text-disabled")
}

/// Superfície elevada de controle (trecho fora de foco).
#[must_use]
pub fn controle(ctx: &Context) -> Color32 {
    token(ctx, "color-control-pressed")
}

/// A tinta legível sobre um fundo colorido (botão pintado com [`sucesso`], [`aviso`]…): o texto
/// principal ou o invertido do tema, o que tiver mais contraste WCAG com o fundo.
#[must_use]
pub fn tinta_sobre(ctx: &Context, fundo: Color32) -> Color32 {
    let a = texto(ctx);
    let b = token(ctx, "color-text-inverse");
    if contraste(a, fundo) >= contraste(b, fundo) {
        a
    } else {
        b
    }
}

fn luminancia(c: Color32) -> f32 {
    let canal = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * canal(c.r()) + 0.7152 * canal(c.g()) + 0.0722 * canal(c.b())
}

fn contraste(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Botão destrutivo (Pânico, Parar): fundo e tinta.
#[must_use]
pub fn destrutivo(ctx: &Context) -> (Color32, Color32) {
    (
        token(ctx, "color-action-destructive-bg"),
        token(ctx, "color-action-destructive-fg"),
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::app::{AppPianoTutor, config};
    use bancada_casca::Casca;
    use bancada_casca::egui::RawInput;

    /// Nenhum papel cai no magenta (token desconhecido) em nenhum tema do catálogo.
    #[test]
    fn todos_os_papeis_existem_em_todos_os_temas() {
        let mut c = Casca::nova(AppPianoTutor::novo(), config()).expect("tokens e temas");
        let ctx = Context::default();
        for tema in crate::estado::temas() {
            c.definir_aparencia(Some(tema.id), None, None);
            ctx.run_ui(RawInput::default(), |ui| c.desenhar(ui))
                .drop_without_applying_deltas();
            let (fundo, tinta) = destrutivo(&ctx);
            for (papel, cor) in [
                ("sucesso", sucesso(&ctx)),
                ("aviso", aviso(&ctx)),
                ("perigo", perigo(&ctx)),
                ("info", info(&ctx)),
                ("pendente", pendente(&ctx)),
                ("info_sutil", info_sutil(&ctx)),
                ("aviso_sutil", aviso_sutil(&ctx)),
                ("destaque", destaque(&ctx)),
                ("texto", texto(&ctx)),
                ("texto_suave", texto_suave(&ctx)),
                ("texto_desabilitado", texto_desabilitado(&ctx)),
                ("controle", controle(&ctx)),
                ("destrutivo", fundo),
                ("destrutivo-tinta", tinta),
            ] {
                assert_ne!(
                    cor,
                    Color32::MAGENTA,
                    "{papel} sem token no tema {}",
                    tema.id
                );
            }
            for fundo in [sucesso(&ctx), aviso(&ctx), perigo(&ctx), info(&ctx)] {
                let tinta = tinta_sobre(&ctx, fundo);
                assert!(
                    contraste(tinta, fundo) >= 3.0,
                    "tinta {tinta:?} sobre {fundo:?} no tema {}",
                    tema.id
                );
            }
        }
    }
}
