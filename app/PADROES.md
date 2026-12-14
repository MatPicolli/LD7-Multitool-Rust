# Padrões para construir um módulo

Guia curto e prático. As regras de comportamento estão em [`../docs/ESPECIFICACAO-UX.md`](../docs/ESPECIFICACAO-UX.md)
(o capítulo 8 vence em caso de conflito). O programa C# em `../src/LD7Multitool` é só referência: não edite.

## Onde ficam os arquivos do módulo

Troque `<m>` pelo id do módulo: `enviar-notas`, `boletos`, `clientes`, `despesas`, `notas-compra`, `comissoes`
(no Rust, com `_`: `enviar_notas`, `notas_compra`).

| Arquivo | O que vai nele |
|---|---|
| `src-tauri/src/modulos/<m>/mod.rs` | `migrar`, `pendencias`, o despachante `#[tauri::command] <m>` e os testes. Pode criar submódulos (`modulos/<m>/importar.rs`) |
| `src/telas/<m>/index.tsx` | A tela (componente padrão, recebe `PropsTela`). Pode criar outros arquivos na mesma pasta |
| `src/telas/<m>/Ajustes.tsx` | A seção do módulo na tela Ajustes (componente padrão, recebe `PropsAjustes`) |

### Não mexa (arquivos comuns; peça mudanças em vez de editar)

`src-tauri/Cargo.toml`, `src-tauri/capabilities/`, `src-tauri/src/{lib,db,inicio,lixeira,sistema}.rs`,
`src-tauri/src/comum/`, `src-tauri/src/modulos/mod.rs`, `src/App.tsx`, `src/App.css`, `src/modulos.ts`,
`src/comum/`, `src/telas/index.ts`, `src/telas/{Inicio,Ajustes,Lixeira}.tsx`, `package.json`.

Precisa de um utilitário comum que não existe? Escreva-o dentro do seu módulo e anote no relatório
para ser promovido a `comum` depois.

## Rust

### O contrato do módulo

```rust
pub const VERIFICA: bool;   // true se `pendencias` olha algo de verdade (o cartão pode dizer "Em dia")
pub fn migrar(con: &Connection) -> Result<(), String>;
pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String>;
#[tauri::command]
pub async fn <m>(app: tauri::AppHandle, acao: String, args: serde_json::Value) -> Result<serde_json::Value, String>;
```

`inicio.rs` chama `pendencias` de cada módulo; `db::preparar` chama `migrar` na abertura, dentro de uma
transação, na ordem enviar_notas, boletos, clientes, despesas, notas_compra, comissoes.

### Despachante

Uma ação = um braço do `match`. Argumentos com `arg`, resposta com `json`, banco com `db::no_banco`
(roda fora da thread da tela):

```rust
use super::{arg, desconhecida, json};
use crate::db;

#[tauri::command]
pub async fn boletos(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    match acao.as_str() {
        "listar" => json(db::no_banco(listar).await?),
        "marcar_recebido" => {
            let ids: Vec<i64> = arg(&args, "ids")?;
            json(db::no_banco(move |con| marcar_recebido(con, &ids)).await?)
        }
        _ => Err(desconhecida("Boletos", &acao)),
    }
}
```

O `app` dá acesso a área de transferência (`sistema::copiar_por_um_tempo(&app, senha, 30)`), diálogos e eventos.
Se ainda não usar, chame o parâmetro de `_app`.

### Migração

Só mudanças ADITIVAS e idempotentes: o programa antigo usa o mesmo arquivo durante a transição.

```rust
pub fn migrar(con: &Connection) -> Result<(), String> {
    db::adicionar_coluna(con, "boletos", "pagina", "INTEGER NOT NULL DEFAULT 0")?;   // só cria se faltar
    con.execute_batch("CREATE INDEX IF NOT EXISTS ix_boletos_validade ON boletos(validade);").map_err(|e| e.to_string())
}
```

Nada de DROP, RENAME ou mudar formato. Datas `yyyy-MM-dd`, dinheiro em texto invariante (`'1325.41'`),
CPF/CNPJ só dígitos. INSERTs sempre com lista de colunas.

### Lixeira (spec 5.18) — vale para TODA consulta

- Toda consulta de listas, pesquisas, totais, cartões, fechamento e sugestões filtra `excluido_em = ''`
  nas tabelas `cadastros_email`, `cadastro_email_destinatarios`, `boletos`, `clientes`, `representantes`,
  `comissoes`, `despesas`, `despesas_lancamentos`. Filho de pai na Lixeira também some: junte com o pai
  (`... JOIN despesas d ON d.id = l.despesa_id AND d.excluido_em = ''`).
- **Chaves continuam ocupadas** por itens na Lixeira: código de cliente (e o próximo código livre), CPF/CNPJ
  ('Este CNPJ é do cliente 0492, que está na Lixeira.' ['Restaurar']), `chave_origem` das contas de despesa
  (a busca não recria), `ChaveImportacao` das comissões, vínculo de NF-e do boleto. Ou seja: checagens de
  duplicidade NÃO filtram `excluido_em`.
- Excluir = `lixeira::excluir(con, "boletos", &ids)` (os filhos vão junto com o mesmo carimbo). Na tela,
  use `excluirParaLixeira` + aviso com 'Desfazer' chamando `restaurarDaLixeira`. Nunca `DELETE`.
- Representante na Lixeira: clientes mostram o nome com '(na Lixeira)'.
- Exceção ao "nunca `DELETE`": o 'Desfazer' logo depois de uma importação (Boletos, Comissões e Clientes) apaga
  de vez só as linhas que acabaram de entrar e ninguém mexeu (Boletos: A receber, nunca enviados; Comissões:
  sem `venda_id`; Clientes: linha igual à gravada, e o representante criado só se nenhum cliente que ficou o usa). Na Lixeira elas deixariam a chave de importação ocupada por 30 dias e impediriam importar de novo.
- Memória interna que a pessoa não vê na tela (ex.: `notas_compra_cnpj`, o que o programa aprendeu ao guardar notas) não passa pela Lixeira: o 'Desfazer' do guardar apaga as linhas daquela nota.

### Erros

`Err(String)` é a frase para a pessoa (spec 5.1: o que aconteceu, o que foi preservado, o que fazer).
Detalhe técnico vai depois do separador, e é gravado no `registro-erros.txt`:

```rust
.map_err(|e| erro::com_detalhes("Não consegui gravar o boleto. Nada foi alterado.", &e.to_string()))?
```

### Utilitários (`crate::comum`)

| Módulo | Assinaturas |
|---|---|
| `config` | `obter(con, chave) -> String` ("" se não existe) · `definir(con, chave, valor)` |
| `datas` | `hoje()` · `iso(d)` · `ler_iso(&str) -> Option<NaiveDate>` · `br(d)` · `iso_para_br(&str)` · `ler_br(&str)` (dd/MM/yyyy, d/M/yy, yyyy-MM-dd; yy ≤ 49 → 20yy) · `br_para_iso(&str) -> Option<String>` · `mes_ano(d)` "MM/aaaa" |
| `dinheiro` | `ler_banco(&str) -> Decimal` (inválido = 0) · `para_banco(Decimal) -> String` · `formatar(v)` "R$ 1.234,56" · `numero(v)` "1.234,56" · `ler_digitado(&str) -> Option<Decimal>` |
| `texto` | `chave(&str)` (sem acento/pontuação, minúsculas) · `casa(&[&str], consulta) -> bool` · `digitos(&str)` · `plural(n, "boleto", "boletos")` |
| `segredo` | `Senha { texto, ilegivel }` · `proteger(&str) -> Result<"dpapi:...">` · `revelar(&str) -> Senha` (formato Core/Segredo.cs) · `proteger_smtp` / `revelar_smtp` (formato ConfigSmtp.cs, base64 sem prefixo). Ilegível nunca é erro: `texto` vazio e `ilegivel = true` |
| `febraban` | `ler(texto) -> Option<LinhaLida { linha, valor, vencimento }>` (Despesas/Febraban.cs) · `vencimento_do_fator(u32)` (ciclo reiniciado em 22/02/2025) · `ler_boleto(&[String] páginas, nome_arquivo) -> Vec<BoletoLido>` (LeitorBoletoPdf.cs; campo não lido = `None`, para a tela pedir conferência) |
| `pdf_texto` | `paginas(&Path) -> Result<Vec<String>>` · `paginas_de(&[u8])` |
| `pdf` | `Pdf::novo(titulo, Orientacao::{Retrato,Paisagem})`, `.texto`, `.texto_em(.., largura, .., Alinhar)`, `.medir`, `.linha`, `.retangulo`, `.nova_pagina`, `.salvar(&Path)` (pontos, y a partir do topo, fonte Segoe UI do Windows) · `tabela(titulo, subtitulo, orientacao, &[Coluna], &[Vec<String>]) -> (Pdf, y_final)` · `caminho_livre(pasta, nome)` (não sobrescreve: "nome (2).pdf") |
| `email` | `ContaEnvio::carregar(con)` / `.configurada()` / `.salvar(con, Some(nova_senha))` (senha só muda se vier `Some`) · `enviar(&conta, &para, assunto, corpo, &anexos)` (bloqueante: rode em `spawn_blocking`) · `abrir_imap(servidor, porta, ssl, usuario, senha)` · `ler_mensagem(&[u8]) -> Option<MensagemLida { de, assunto, texto, anexos }>` |
| `http` | `cliente(segundos) -> reqwest::Client` (agente de navegador, cookies) · `texto(&cliente, url).await` · `traduzir(&reqwest::Error)` |
| `erro` | `com_detalhes(frase, detalhe)` · `registrar(texto)` |

Outros: `db::no_banco`, `db::abrir`, `db::adicionar_coluna`, `db::coluna_existe`, `db::pasta_dados()` (onde gravar PDFs gerados),
`lixeira::{excluir, restaurar}`, `modulos::enviar_notas::envio::{registrar_envio, registrar_falha}` (histórico Enviados, com `origem`), `modulos::enviar_notas::{pasta_boletos, conflito}` (a pasta dos boletos é uma só, Q-G1), `modulos::{arg, json, desconhecida, contar_e_somar, Pendencia}`, `sistema::copiar_por_um_tempo`.

### Pendências do Início

Uma `Pendencia` só existe com quantidade > 0. `filtro` diz como a tela do módulo abre. Valores já combinados
(a tela deve entendê-los):

| Módulo | Filtros |
|---|---|
| boletos | `vencidos`, `vencendo`, `protestados`, `conferir`, `sem-pdf`, `sem-nota`, `nao-enviados`, `importar`, `escolher-pasta` (vai a Ajustes › Boletos para escolher entre as duas pastas antigas) |
| despesas | `vencidas`, `vencendo`, `faltam`, `completar`, `atencao`, `senhas` (itens com senha ilegível) |
| comissoes | `a-pagar-vendedor`, `vencidas`, `vencendo`, `fechar-mes` (abre o Fechar mês), `importar` (Para começar) |
| enviar-notas | `cadastrar` (Para começar), `nao-enviadas`, `sem-contato`, `falhas`, `repetidos`, `enviados` (aba Enviados; usado pelo 'Ver enviados' de Boletos) |
| clientes | `importar` (Para começar), `representantes-incompletos`, `documento-em-dobro` |
| notas-compra | `defeito` (fotos que não abrem) |
| ajustes | `geral`, `lixeira` ou o id de um módulo (abre a seção dele) |

Pode criar filtros novos para pendências novas do seu módulo; documente no `mod.rs`.

### Testes

Banco em memória: `let con = db::banco_de_teste();` (esquema completo já preparado). Arquivos em pasta
temporária (`std::env::temp_dir()` + nome único). Servidores falsos em `127.0.0.1` (veja os testes de
`comum/email.rs` e `comum/http.rs`). NUNCA rede de verdade, nunca pastas reais, nunca o `dados.db` em uso.
Para testar a migração numa cópia do banco real:
`LD7_TESTE_BANCO=C:/temp/copia.db cargo test -- --ignored preparar_copia`.

Antes de entregar: `cargo test`, `cargo clippy --all-targets` sem avisos, e `npm run build`.

## Tela (React)

```tsx
import { useEffect, useMemo, useState } from "react";
import { BarraAcoes, Cabecalho, EstadoVazio, Pesquisa, Situacao, Tabela, casa, chamar, reais, useAvisos, type PropsTela } from "../../comum";

export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio }: PropsTela) {
  const [boletos, setBoletos] = useState<Boleto[]>([]);
  const [busca, setBusca] = useState("");
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  useEffect(() => { chamar<Boleto[]>("boletos", "listar").then(setBoletos).catch(avisarErro); }, []);
  useEffect(() => { /* aplica `filtro` ("vencidos"...) */ }, [filtro, pedido]);
  const visiveis = useMemo(() => boletos.filter((b) => casa([b.nome, b.nosso_numero, b.valor], busca)), [boletos, busca]);
  ...
}
```

- `chamar<T>(modulo, acao, args)` invoca o despachante. Erros chegam como texto; mostre com `<MensagemErro erro={e}>`
  perto do problema ou `avisarErro(e)` quando for algo em segundo plano.
- Depois de gravar algo que muda pendências, chame `atualizarInicio()`.
- `marcarAndamento(true)` mostra 'em andamento' no item do menu (trabalho começado e não guardado).
- `ativo` é true quando a tela está visível: atalhos (`useAtalhos(ativo, {...})`) e foco só com ele.
  A tela não é desmontada ao trocar de módulo (guarda o estado).

### Peças de `src/comum` (importe de `../../comum`)

| Peça | Uso |
|---|---|
| `Cabecalho` | `<Cabecalho modulo="boletos" abrir={abrir}>{botões extras}</Cabecalho>`: nome, para que serve e 'Ajustes' |
| `Tabela` | `<Tabela rotulo="Boletos" colunas={cols} linhas={visiveis} chave={(b) => b.id} selecionadas={sel} aoSelecionar={setSel} multipla nomeLinha={(b) => b.nome} aoAtivar={editar} aoMenu={(b, pos) => setMenu(pos)} aoExcluir={pedirExclusao} destaque={(b) => (vencido(b) ? "perigo" : undefined)} vazio={<EstadoVazio .../>} />`. Coluna: `{ id, titulo, celula: (b) => ..., alinhar?: "fim", largura?: "8rem", aoOrdenar?, ordem?: "ascending" \| "descending" \| "none" }` (com `aoOrdenar` o título vira botão com seta e `aria-sort`; a ordem continua do módulo). Teclas vindas de botões e campos dentro da célula não mexem na linha. Teclado: setas, Home/End, PgUp/PgDn, Espaço, Ctrl+A, Enter, Delete, Shift+F10 |
| `PainelDetalhe`, `ListaDados` | `<div className="area-lista"><Tabela/><PainelDetalhe titulo=... acoes={...}><ListaDados itens={[["Vencimento", "12/12/2026"]]}/></PainelDetalhe></div>` |
| `BarraAcoes`, `Menu` | `<BarraAcoes destaque={{ rotulo: "Importar PDFs", aoClicar }} acoes={[{ rotulo: "Marcar recebido", aoClicar, indisponivel: sel.size ? undefined : "Escolha um boleto na lista" }]} mais={[{ rotulo: "Excluir", aoClicar, perigo: true }]} resumo="3 selecionados · R$ 412,30" foraDaVista={2} aoMostrarSelecionadas={...} />`. Ações `perigo` vão para 'Mais'. Clique-direito: `<Menu acoes={mesmaLista} posicao={pos} aoFechar={...}/>` |
| `Pesquisa`, `Realce` | `<Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo} />` (foco ao abrir, Ctrl+F, Esc limpa) e `<Realce texto={b.nome} consulta={busca} />` nas células |
| `Dialogo`, `Confirmar` | `<Confirmar aberto titulo="Excluir o cliente 0492 · ACME?" perigo="Excluir cliente" alternativa={{ rotulo: "Desativar", aoClicar }} aoConfirmar={...} aoVoltar={...}>Vai para a Lixeira e pode ser restaurado por 30 dias.</Confirmar>` (foco começa em 'Voltar', Esc volta) |
| `useAvisos` | `const { avisar, avisarErro } = useAvisos(); avisar("Boleto de ACME marcado como recebido.", { desfazer: () => chamar(...), acoes: [{ rotulo: "Abrir pasta", aoClicar, dica: caminho }] })`. 'Desfazer' fica ~10 s; Ctrl+Z também desfaz |
| Campos | `<Formulario rotulo="Boleto" aoSalvar={salvar} aoVoltar={voltar}>` com `CampoTexto`, `CampoData` (valor ISO, `aoMudar(iso \| "" \| null)`, `sugerirHoje`), `CampoDinheiro` (valor invariante, `aoMudar(v \| "" \| null)`), `CampoNumero`, `CampoSelecao`, `CampoCaixa`, `CampoAreaTexto`, `CampoSenha` (`guardada: "sim" \| "ilegivel" \| "nao"`; vazio = manter), `CampoPasta` (`tituloDialogo` opcional para a janela de escolher). Todos com `rotulo`, `erro`, `dica`, `obrigatorio`, `aoSair`. Ao salvar com erro: `focarPrimeiroErro()`. Ctrl+S/F8 salvam, Esc volta, Enter vai ao próximo campo |
| `EstadoVazio` | `<EstadoVazio caso="nunca" \| "filtro" \| "em-dia" \| "configurar" \| "fora-do-ar" titulo="Nenhum boleto ainda" texto="..." acoes={<Button ...>Importar PDFs</Button>} />` (spec 5.6: sempre uma saída) |
| `Situacao` | `<Situacao tom="perigo">Vencido há 5 dias</Situacao>` (palavra + ícone). `prazo(vencimentoIso, { feminino, avisoDias: 2 })` devolve `{ texto, tom }` |
| `MensagemErro` | `<MensagemErro erro={e} preservado="O rascunho continua salvo." acoes={<Button>Tentar de novo</Button>} />` |
| Formato | `reais("1325.41")` "R$ 1.325,41" · `numero(v)` · `somar(["1.5","2"])` (exato, sem float) · `lerDinheiro(texto)` · `isoParaBr` · `brParaIso` · `hojeIso()` · `diasEntre` · `plural(n, "boleto", "boletos")` · `documento(digitos)` (máscara CPF/CNPJ) · `chave`, `casa` |
| Sistema | `lerAjustes([chaves])`, `salvarAjuste(chave, valor)` (recusa chaves com "senha": senha vai pelo despachante, cifrada) · `abrirArquivo(caminho)` · `mostrarNaPasta(caminho)` · `abrirSite(url)` · `pastaExiste` · `escolherPasta(titulo, atual)` · `escolherArquivos(titulo, [{ nome: "PDF", extensoes: ["pdf"] }], varios)` · `escolherOndeSalvar` · `copiar(texto)` · `excluirParaLixeira(tabela, ids)` / `restaurarDaLixeira(tabela, ids)` |
| `useAtalhos` | `useAtalhos(ativo, { "Ctrl+N": cadastrar, "F5": recarregar, "F1": ajuda })` |

### Padrões da spec no código

- 5.1 erro: frase do Rust + `MensagemErro`/`avisarErro`; o técnico vai para 'Ver detalhes' e para o registro.
- 5.2 validação: valide em `aoSair` e ao salvar; `erro` embaixo do campo; destaque desabilitado com o motivo ao lado.
- 5.3 confirmação: `Confirmar` com identificação completa, o que se perde, se dá para desfazer, botão verbo + objeto.
- 5.4/5.5 desfazer e conclusão: `avisar(texto, { desfazer, acoes })`, sem modal, sem exclamação.
- 5.6 vazio: `EstadoVazio` com o caso certo e uma saída.
- 5.7 pesquisa: `Pesquisa` + `casa` (ignora acento, maiúsculas e pontuação); nunca selecione sozinho um resultado.
- 5.8 situação: `Situacao` (palavra + ícone, vocabulário da spec).
- 5.9 seleção: `Tabela` + `PainelDetalhe` + `BarraAcoes`; destrutivas em 'Mais'; menu do clique-direito igual.
- 5.10 um destaque: só `destaque` da `BarraAcoes` é `primary`. Todo o resto é `soft`.
- 5.13 datas: nunca pré-preencha com hoje o que define destino ou dinheiro (`CampoData` com `sugerirHoje`).
- 5.15 teclado: tudo alcançável por teclado; ícone sempre com texto ou `label`.
- 5.16 texto: `plural`, `reais`, `documento`. Sem emoji, sem exclamação, botões de 1–2 palavras com verbo primeiro.
- 5.17 senhas: `CampoSenha`; nunca devolva senha decifrada para a tela (exceto 'Copiar senha' via `copiar_por_um_tempo`).
- 5.18 Lixeira: veja acima.

### Ajustes do módulo

`src/telas/<m>/Ajustes.tsx` aparece como aba em Ajustes. Use `lerAjustes`/`salvarAjuste` e os campos comuns.
Quem é dono de quê: a **Conta de envio** (smtp_*) fica em Ajustes de Enviar notas (Boletos usa a mesma);
o **E-mail das contas** (despesas_imap_*) fica em Ajustes de Despesas. Senhas são gravadas pelo despachante do
módulo com `ContaEnvio::salvar` ou `segredo::proteger`.

Chaves de configuração já usadas pelo programa antigo: `smtp_servidor`, `smtp_porta`, `smtp_ssl`, `smtp_usuario`,
`smtp_senha`, `smtp_remetente`, `autoemail_pasta_nfe`, `autoemail_pasta_boletos`, `autoemail_assunto_modelo`,
`autoemail_corpo_modelo`, `boletos_pasta_pdfs`, `boletos_assunto_modelo`, `boletos_corpo_modelo`,
`comissoes_percentual_padrao`, `comissoes_linhas_em_branco`, `despesas_catalogo_semeado`, `despesas_pasta_downloads`,
`despesas_dias_busca`, `despesas_imap_servidor`, `despesas_imap_porta`, `despesas_imap_ssl`, `despesas_imap_usuario`,
`despesas_imap_senha`, `notasentrada_pasta_raiz`. Novas: `ld7_dados_trazidos_em`, `ld7_dados_trazidos_visto`,
`inicio_passos_pulados`. Prefixe chaves novas com o módulo.

## Princípio de não remover

Nenhuma funcionalidade do programa antigo pode sumir. O que hoje está só no clique-direito continua no
menu do clique-direito e ganha botão visível (na `BarraAcoes` ou no 'Mais').
