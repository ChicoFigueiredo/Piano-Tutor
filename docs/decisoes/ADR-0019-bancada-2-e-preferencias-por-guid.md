# ADR-0019 — Bancada 2 e preferências por GUID

**Status:** PROPOSTA — 2026-12-06 · **Substitui em parte:** [ADR-0010](ADR-0010-preferencias-em-sqlite-com-perfis.md) (o formato de gravação; os Perfis continuam)

A Bancada 2.0 passou a ser dona da aparência (paleta, tipografia, métricas, ícones de interface, moldura da janela e componentes). O titular pediu que o Piano Tutor adote a versão mais recente, mantenha a linha visual e deixe de fazer o que a Bancada já faz.

Decisões tomadas com o titular:

- **Versão:** Bancada 2.0.2, que é a 2.0.1 mais o menu de contexto por item do menu lateral e a largura do menu persistida (recursos que o Piano Tutor já usava num branch sem tag).
- **Temas:** os oito temas do Piano ficam como Temas de compatibilidade, com os mesmos ids e Grafite como padrão; os dez temas do Design System aparecem na mesma lista. A lista duplicada no app sai.
- **Moldura:** barra de título própria da Bancada.
- **Ícones:** os de interface vêm do catálogo da Bancada; os de música continuam como glifos do app (`FamiliaDeIcones::com_base`).
- **Componentes:** transporte, barra de posição com loop, barra de progresso e escolha do dispositivo MIDI passam a ser os da Bancada.
- **Preferências:** saem as seções texto `chave=valor` da tabela `preferencias` e entra o `bancada-preferencias` com `ArmazenamentoSqlite`, no mesmo banco dos Perfis. Cada Perfil é um escopo de usuário; porta MIDI e SoundFont são Preferências de máquina. As preferências da casca (tema, densidade, painéis) continuam por Perfil, lidas pelo `MapaDeLegado::casca()`.

**Por que não esperar a casca adotar o crate (Bancada ADR-0007):** o titular preferiu migrar já, para o Piano Tutor ficar no formato final de uma vez. O risco é perder escolhas na migração; por isso os dados antigos são lidos e convertidos na primeira abertura, e o teste com Perfis reais é feito no cerebro antes do merge.

**Consequências:** a migração é de mão única (a versão antiga do app não lê o formato novo). Um teste no Mac Neo, com Perfil novo, não exercita a migração de dados reais; só o cerebro exercita.
