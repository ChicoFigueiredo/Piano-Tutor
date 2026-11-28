# Qual versão estou testando

Cada binário do Piano Tutor carrega a própria identificação, por exemplo:

```
Piano Tutor 0.1.0 · bb6ce6d de 2026-11-28 · bancada 6d296a7
```

- `0.1.0`: versão do pacote (`Cargo.toml`).
- `bb6ce6d de 2026-11-28`: commit do Piano Tutor em que o binário foi compilado e a data dele. Se aparecer `+alterações`, o build tinha mudanças não commitadas e não corresponde a nenhum commit publicado.
- `bancada 6d296a7`: rev da `bancada-casca` usada no build, lida do `Cargo.lock`. `local` indica um `[patch]` de caminho local.

Onde ver: barra de status (canto inferior esquerdo), tela de abertura, Ajuda › Sobre e `piano-tutor --version`.

Regra para homologação: todo registro de teste no cerebro anota essa linha. Um teste vale para o commit e a rev da bancada anotados, não para "a versão de hoje".

## Bancada

O Piano Tutor depende da `bancada-casca` por `git` + `rev` fixa no `crates/piano-tutor-app/Cargo.toml`. A rev atual (`6d296a7`) está no branch `claude/piano-tutor-controles-ribbon` da bancada, que não entrou na `main` dela. Quando a bancada publicar uma versão com tag, o Piano Tutor passa a usar `tag = "..."` e a mudança de versão vira um commit próprio aqui, com os testes da tela rodados de novo.
