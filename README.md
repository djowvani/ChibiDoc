# DOCX Viewer

Leitor nativo e ultraleve de arquivos `.docx` para Windows, escrito em Rust.

O objetivo é o mesmo de um leitor de PDF como o SumatraPDF: abrir o arquivo e já ver as páginas na tela, com inicialização rápida, pouco uso de memória e um único `.exe` sem Electron, WebView2, LibreOffice ou Microsoft Word.

## O que ele faz

- Abre `.docx` (OOXML) direto, sem ferramentas externas
- Mostra o documento em folhas paginadas (A4 por padrão, respeitando `w:pgSz` / `w:pgMar`)
- Títulos, estilos, negrito, itálico, sublinhado, tachado, cores, destaque e hiperlinks
- Listas com marcadores e numeradas, inclusive níveis aninhados
- Tabelas com bordas, sombreamento e células mescladas (`gridSpan`)
- Imagens PNG/JPEG embutidas
- Quebras de página e paginação automática
- Texto em UTF-8, incluindo acentuação do português (`ç, ã, õ, á, é, í, ó, ú`)
- Arrastar e soltar, `Ctrl+O`, zoom, busca e navegação por teclado

## Atalhos

| Ação | Atalho |
| --- | --- |
| Abrir arquivo | `Ctrl+O` |
| Buscar | `Ctrl+F` |
| Próximo / anterior resultado | `Enter` / `Shift+Enter` |
| Zoom | `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl` + roda do mouse |
| Ajustar à largura | `Ctrl+W` ou botão **Ajustar** |
| Página anterior / seguinte | `PageUp` / `PageDown` |
| Início / fim | `Home` / `End` |
| Rolar | setas, roda do mouse |

Também é possível abrir um arquivo pela linha de comando:

```bat
docx-viewer.exe C:\caminho\documento.docx
```

O Windows usa esse mesmo argumento quando o `.docx` é aberto com este programa.

## Compilar no Windows

Pré-requisitos:

1. [Rust](https://rustup.rs/) (toolchain estável, MSVC)
2. Visual Studio Build Tools com o workload **Desktop development with C++**

No PowerShell, na pasta do projeto:

```powershell
rustup default stable
cargo build --release
```

O executável fica em:

```text
target\release\docx-viewer.exe
```

A build de release usa `lto`, `strip`, `codegen-units = 1` e `opt-level = 3` para inicialização rápida e binário enxuto. Em modo release o programa usa o subsistema Windows, então não aparece janela de console ao abrir um `.docx` com dois cliques.

### Cross-compile a partir do Linux

```bash
sudo apt-get install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

O `.exe` sai em `target/x86_64-pc-windows-gnu/release/docx-viewer.exe`.

## Usar como leitor padrão de `.docx`

O Windows 10/11 protege o aplicativo padrão com um hash de usuário. O caminho mais simples é:

1. Copie `docx-viewer.exe` para uma pasta fixa, por exemplo `C:\Program Files\DocxViewer\`
2. Clique com o botão direito em um arquivo `.docx` → **Abrir com** → **Escolher outro aplicativo**
3. Selecione `docx-viewer.exe` e marque **Sempre usar este aplicativo**

Para registrar o programa na lista **Abrir com**, use o modelo em [`windows/docx-viewer.reg`](windows/docx-viewer.reg) (ajuste o caminho do `.exe`) ou o script:

```powershell
powershell -ExecutionPolicy Bypass -File .\windows\register-docx-viewer.ps1 -ExePath "C:\Program Files\DocxViewer\docx-viewer.exe"
```

Depois, se o Windows ainda abrir o Word, defina o padrão em **Configurações → Aplicativos → Aplicativos padrão**.

## Amostra e testes

O arquivo [`samples/amostra.docx`](samples/amostra.docx) inclui títulos, texto em português, formatação inline, listas, tabela, imagem e várias páginas.

```bash
cargo test
cargo run -- samples/amostra.docx
cargo run -- --screenshot preview.png samples/amostra.docx
cargo run -- --export-pages pages samples/amostra.docx
```

## Arquitetura

- `zip` + `quick-xml`: leitura do pacote OOXML
- layout próprio em pontos tipográficos, com paginação
- `fontdue`: rasterização de glifos (Calibri/Carlito/Liberation/Segoe no sistema)
- `tiny-skia` + `softbuffer` + `winit`: janela nativa com renderização em software, sem GPU obrigatória

Tags XML desconhecidas são ignoradas com segurança para que arquivos reais do Word ou do Google Docs não derrubem o leitor.

## Limitações

Este é um leitor, não um editor. Cabeçalhos/rodapés, caixas de texto flutuantes, SmartArt e fontes incorporadas complexas podem aparecer de forma simplificada. O texto principal, listas, tabelas e imagens do corpo do documento são o foco.
