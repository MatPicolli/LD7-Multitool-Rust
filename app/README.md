# LD7 Multitool — versão Tauri (em construção)

Reescrita do LD7 Multitool em **Tauri 2 + Rust** (backend) e **React + TypeScript** (tela), com o design system **Relevo**.
O comportamento de cada tela segue [`../docs/ESPECIFICACAO-UX.md`](../docs/ESPECIFICACAO-UX.md) — leia antes de mexer.
O programa C# (`../src/LD7Multitool`) continua no repositório como referência das regras até ser substituído.

## Rodar

Pré-requisitos (Windows): Rust, Node.js, Build Tools do Visual Studio (C++) e WebView2.

```powershell
npm install
npm run tauri dev
```

Em desenvolvimento o programa lê **`app/dev-data/dados.db`** — uma CÓPIA do banco, nunca o arquivo em uso.
Copie o `dados.db` do programa antigo para lá (a pasta está no `.gitignore`: tem dados de clientes).
Para usar outro arquivo, defina a variável `LD7_DADOS` com o caminho.
No programa gerado (`npm run tauri build`), o `dados.db` fica ao lado do executável, como no antigo.

Testes do backend:

```powershell
cd src-tauri; cargo test
```

## Onde fica cada coisa

Para construir um módulo, leia [`PADROES.md`](PADROES.md).

| Caminho | O que é |
|---|---|
| `src/relevo/` | Design system Relevo: `bundle.js`/`bundle.css` copiados do artifact (sem o `@import` do Google Fonts: o app funciona offline, a fonte Montserrat vem do pacote `@fontsource/montserrat`), `tokens.css` gerado do `tokens.json`, tipos em `types.d.ts` |
| `src/modulos.ts` | Menu: módulos, grupos (Lojão da 7 / MILITARI) e atalhos Ctrl+0…6 |
| `src/comum/` | Peças comuns da tela (tabela, campos, avisos, diálogos…) e a ponte com o Rust |
| `src/telas/` | Início, Ajustes, Lixeira e uma pasta por módulo (`telas/<modulo>/index.tsx` e `Ajustes.tsx`) |
| `src-tauri/src/db.rs` | Caminho do `dados.db`, abertura e preparação (esquema aditivo, migrações dos módulos, Lixeira) |
| `src-tauri/src/lixeira.rs` | Lixeira (spec 5.18): excluir, restaurar, listar, apagar depois de 30 dias (antes grava uma cópia do banco em `copias/`, ficam as 10 mais recentes) |
| `src-tauri/src/comum/` | Utilitários: dinheiro, datas, configuração, senhas (DPAPI), FEBRABAN, PDF, e-mail, HTTP |
| `src-tauri/src/modulos/<modulo>/` | Regras, pendências do Início e ações de cada módulo |
| `src-tauri/src/inicio.rs` | Tela Início: junta as pendências dos módulos, avisos do programa e 'Para começar' |

## Estado

Pronto: casco (menu, atalhos, título da janela, lembrar tamanho/posição), abertura que pergunta antes de trazer os
dados da versão anterior (`PrimeiraExecucao.tsx`), esquema completo, Lixeira, tela Início (pendências, avisos, 'Para começar'), Ajustes,
peças comuns e utilitários, e os seis módulos:

| Módulo | O que tem |
|---|---|
| Enviar notas (6.1) | Contatos com situação da última nota, envio com a conta SMTP compartilhada, histórico Enviados (com os envios de Boletos e as falhas), assistente da conta, pastas e texto do e-mail |
| Boletos (6.2) | Abas e contadores, lançar e corrigir, importar PDFs da pasta com conferência, ligação com as notas, envio por e-mail, Ajustes |
| Clientes (6.3) | Cadastro com busca de CNPJ e CEP, ficha em PDF, importação CSV, representantes |
| Comissões (6.4) | Parcelas, lançar venda, Fechar mês com Fechamentos, importar planilha, imprimir tabela |
| Despesas (6.5) | Itens e contas, busca automática (pasta, e-mail IMAP só leitura, site), Acesso com senhas cifradas |
| Notas de compra (6.6) | Separar fotos por fornecedor e data, prévia, juntar ou outra nota, desfazer, visualizador |

A pasta dos boletos é um ajuste só (Q-G1): Enviar notas e Boletos leem `modulos::enviar_notas::pasta_boletos`
e gravam as duas chaves antigas. Se as duas chaves apontam para pastas diferentes e ninguém escolheu, ela
devolve vazio: importar PDFs, anexar o boleto no envio e o Início ficam bloqueados até a escolha em Ajustes.

Ainda não conferido numa janela de verdade, tela por tela: foco, arrastar arquivos, layout a 200%, e os
envios e buscas com servidores reais (os testes usam servidores falsos em 127.0.0.1).
