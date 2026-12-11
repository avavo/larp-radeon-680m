# Avaliação de compatibilidade: port RX 580

Data da avaliação: 2026-12-11. O port de referência é `bymsec/victory-rx580`, commit `533901a4adc77b69e80072069e4e6e82f380f445` (main). A base restaurada é `avavo/larp-radeon-680m`, commit `70c0a18efce36126fa19dadb30201e7ec7a43ac8`, tag pública `v1.0.2`.

## Fontes consultadas

- README do port: https://github.com/bymsec/victory-rx580 (resolução 720p/936p/1080p, upscalers, menu de mods, controles e watchdog).
- Notas técnicas: https://raw.githubusercontent.com/bymsec/victory-rx580/main/rx580/NOTES.md (flags `VICTORY_*`, limitações e riscos medidos em uma RX 580).
- Menu RX 580: https://github.com/bymsec/victory-rx580/tree/main/rx580/modmenu (opções de passes, detalhe/LOD, luz, áudio, frame generation e diagnóstico de shaders).
- Script de inicialização: https://raw.githubusercontent.com/bymsec/victory-rx580/main/rx580/run_rx580.ps1 (configuração/patches específicos do port e watchdog de memória).
- Repositório-base atual: https://github.com/avavo/larp-radeon-680m (README e build).
- Release-base pública: https://github.com/avavo/larp-radeon-680m/releases/tag/v1.0.2 (asset `larp-radeon-680m-v1.0.2.zip`; SHA-256 publicado: `72ed951be4638d7a3ecd15b94b02aff643a4e411b7c01be867c001ff36781776`).

## O que já existe na base LARP

A tabela `crates/larp-game/src/settings.rs` e o menu F10 já expõem resolução (incluindo 1280×720, 1664×936 e 1920×1080), upscaler próprio/DLSS/FSR e escalas até 0,25, limite de quadros, frame generation, nitidez, exposição, redução de textura, distância de LOD e várias opções de qualidade, sombras, água, volumetria e reflexos. As configurações são persistidas em `settings.ini`; o menu oferece controle por teclado/controle. `docs/environment-variables.md` também lista recursos de diagnóstico e opções de desempenho existentes.

## Não portar sem reimplementação e validação própria

- Listas `rx580/skip/*.txt` e `VICTORY_SKIP_FILE`/`VICTORY_SKIP_PIPELINES`: hashes e semântica são próprios daquele runtime/build. As próprias notas relatam que desligar passes dependentes pode deixar fantasmas ou áreas pretas; algumas listas e grupos são experimentais.
- Patches `VICTORY_PATCH` e endereços/immediates de `run_rx580.ps1`: são bytes/RVAs de outro executável/fork, não reutilizáveis no LARP.
- Ajustes de fila/barreira, capacidade de mesh, threads e `VICTORY_*`: implementam caminhos internos distintos. Copiá-los por nome ou valor não altera o LARP de forma segura e poderia introduzir travamento/reset do dispositivo.
- Frame generation em GPU secundária: explicitamente experimental e com tearing em baixo FPS segundo as notas do port; não habilitar por padrão.
- Watchdog RX 580: termina o processo à força acima do limiar de memória. Isso pode perder progresso não salvo, portanto não ativar nem instalar automaticamente.
- Desligar áudio ou passes de imagem reduz qualidade/funcionalidade e não é um default seguro.

A integração deve priorizar opções que o LARP já implementa e manter os defaults do runtime conservadores. A única exceção é o limite manual de streaming de 2000 MB pedido para o perfil Radeon 680M; ele não altera outros settings. Só se adicionam controles quando já há implementação específica e testes locais. Um build/teste do runtime não substitui uma validação real dentro do jogo.

## Resultado da integração

A branch agora expõe o orçamento `stream_budget` no launcher e no F10 como **LARP stream budget (MB)**. No F10, Default segue o launcher, Automatic usa o limite do jogo somente quando escolhido, e limites manuais de 1500/2000/2500/3977/6236 MB só são aplicados no próximo início. O launcher avisa que limites baixos podem causar recargas repetidas e não termina o jogo. Isso oferece controle reversível de memória sem trazer o watchdog destrutivo do RX 580.

O pacote instalado estava com o executável construído no commit `63cd615`, anterior à correção `1958b79` que já está no clone restaurado. O novo runtime será construído do commit `70c0a18`, que inclui a correção para preservar a qualidade manual de textura sob pressão UMA e o teste correspondente. A compilação/testes, a instalação, tag e publicação da release ainda serão registrados após validação.
