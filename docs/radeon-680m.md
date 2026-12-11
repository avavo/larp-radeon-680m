# Radeon 680M

A Radeon 680M é uma GPU integrada baseada em RDNA 2. Ela usa a memória do sistema, por isso o desempenho depende da largura de banda da RAM, do limite de energia do notebook e da quantidade de memória disponível para o sistema operacional.

## Antes de iniciar

Use um driver AMD recente para o modelo do processador. Prefira o modo de energia de melhor desempenho enquanto testa. Memória em dois canais costuma melhorar a largura de banda disponível para a 680M.

Deixe o arquivo de paginação do Windows como **Gerenciado pelo sistema**. A primeira compilação de shaders pode usar bastante memória do sistema, mesmo quando o jogo está configurado para uma resolução baixa.

Feche navegadores, gravadores, overlays e máquinas virtuais antes de comparar desempenho. Meça sempre no mesmo local do jogo, porque a compilação de shaders e o carregamento de texturas variam por área.

## Configuração inicial

Comece com o perfil **Series S** no launcher. Use 1280×720 ou 1600×900 e FSR Quality. Se a taxa de quadros oscilar muito, use 720p com FSR Balanced.

Use um limite de 30 FPS durante o primeiro teste. Um sistema com memória rápida e refrigeração adequada pode testar 40 FPS depois. Frame generation deve ficar desligado até a imagem base manter uma taxa estável.

A configuração `stream_budget` limita a quantidade de dados que o título tenta manter em streaming. Ela aparece na aba **Game** e, dentro do jogo, na página Picture do **F10** como **LARP stream budget (MB)**. O perfil começa em `2000` MB manual para a 680M; no F10, `Default` segue a configuração do launcher, e **Automatic** (limite do jogo) é uma escolha explícita. Se o F9 indicar pressão de memória, reduza manualmente para `1500` MB; `2500` MB é outra opção conforme a RAM disponível. As opções 3977 MB e 6236 MB correspondem aos limites Series S e Series X do jogo. Mudanças feitas no F10 valem no próximo início. Limites excessivamente baixos podem fazer recursos recarregarem repetidamente.

```ini
# options.ini
stream_budget = 2000
```

Se a imagem apresentar falta de detalhe, aumente primeiro a resolução para 900p. Só depois teste textura em nível padrão. Mais memória de textura não corrige uma taxa de quadros limitada pela largura de banda da iGPU.

## Como investigar stutter

1. Abra o overlay com **F9** e observe a memória durante a entrada em uma área nova.
2. Se a memória do sistema subir continuamente, reduza `stream_budget` para `1500` ou diminua Texture Detail em um nível.
3. Se o uso ficar estável, mas a taxa de quadros continuar baixa, teste 720p e confirme o modo de energia do notebook.
4. Depois de alterar o perfil, reinicie o jogo para que caches e configurações sejam aplicados do início.

Stutter apenas na primeira passagem por uma área pode ser compilação de shaders ou carregamento inicial. Compare uma segunda passagem antes de alterar várias opções ao mesmo tempo.

## Frame generation

Primeiro confirme que o jogo mantém uma taxa base estável sem frame generation. Depois habilite FSR frame generation e compare a latência e a regularidade da imagem. A geração de quadros não aumenta a taxa de renderização base e não substitui uma configuração que já está limitada pela 680M.

Se aparecerem quadros pretos, flicker ou pacing irregular, desative frame generation, confirme o modo base e teste novamente com o driver AMD atualizado.

## Relatório de problemas

No launcher, use **Zip logs for a report**. Inclua junto:

- modelo completo do processador;
- quantidade de RAM e se está em canal único ou duplo;
- versão do driver AMD;
- resolução, upscaler, limite de FPS e `stream_budget`;
- área do jogo e momento em que o problema ocorreu.

Não anexe arquivos do jogo ou dados pessoais. O recurso de ziplogs remove o caminho exato do perfil do usuário antes de criar o pacote.
