//! Testes das "Regras que não podem mudar" de Despesas (spec 6.5). Sem rede de verdade: servidores
//! falsos em 127.0.0.1; arquivos só em pastas temporárias; banco em memória.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration as Espera, SystemTime},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::NaiveDateTime;

use super::coleta::*;
use super::*;
use crate::comum::pdf::{Estilo, Orientacao, Pdf};
use crate::lixeira;

// Linhas digitáveis de exemplo: fator 1660 = 14/12/2026, R$ 1.325,41; fator 1661 = 15/12/2026, R$ 200,00.
const LINHA_A: &str = "75691.12345 01234.567890 12345.678901 2 16600000132541";
const LINHA_B: &str = "75691.12345 01234.567890 12345.678901 3 16610000020000";

fn d(a: i32, m: u32, dia: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, dia).unwrap()
}

fn pasta_temp(nome: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("ld7-teste-despesas-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn gerar_pdf(caminho: &Path, paginas: &[&str]) {
    let mut pdf = Pdf::novo("Teste", Orientacao::Retrato).unwrap();
    for (i, t) in paginas.iter().enumerate() {
        if i > 0 {
            pdf.nova_pagina();
        }
        pdf.texto(t, 40.0, 40.0, 10.0, Estilo::Normal);
    }
    pdf.salvar(caminho).unwrap();
}

fn mudar_data(caminho: &Path, dias_atras: u64) {
    let quando = SystemTime::now() - Espera::from_secs(dias_atras * 86_400);
    std::fs::File::options().write(true).open(caminho).unwrap().set_modified(quando).unwrap();
}

fn ajustes(pasta: &str) -> Ajustes {
    Ajustes {
        pasta: pasta.into(),
        dias: 60,
        imap: Imap { servidor: String::new(), porta: 993, ssl: true, usuario: String::new(), senha: String::new(), senha_ilegivel: false },
    }
}

fn item(nome: &str) -> Item {
    Item { nome: nome.into(), ativo: true, ..Default::default() }
}

fn novo_item(con: &Connection, i: Item) -> i64 {
    salvar_item(con, i, None).unwrap()
}

fn conta(despesa_id: i64, vencimento: &str, valor: &str) -> Conta {
    Conta { despesa_id, vencimento: vencimento.into(), valor: valor.into(), ..Default::default() }
}

fn chave(con: &Connection, id: i64) -> String {
    con.query_row("SELECT chave_origem FROM despesas_lancamentos WHERE id = ?1", [id], |r| r.get(0)).unwrap()
}

fn achada(chave: &str, venc: NaiveDate, valor: &str) -> Encontrada {
    Encontrada {
        vencimento: venc,
        valor: dinheiro::ler_banco(valor),
        linha: chave.strip_prefix("linha:").unwrap_or_default().into(),
        caminho: String::new(),
        origem: ORIGEM_PASTA,
        chave: chave.into(),
    }
}

#[test]
fn regra_2_chave_de_origem_unica_por_item_sem_maiusculas_e_ocupada_na_lixeira() {
    let con = db::banco_de_teste();
    let luz = novo_item(&con, item("Luz"));
    let agua = novo_item(&con, item("Água"));
    let lista = [achada("linha:123", d(2026, 12, 14), "10"), achada("arquivo:boleto.pdf", d(2026, 12, 1), "0")];
    let (novas, repetidas, sem_valor) = gravar(&con, luz, &lista, "2026-12-09 10:00:00").unwrap();
    assert_eq!((novas, repetidas, sem_valor.len()), (2, 0, 1));
    // Comparação com as existentes sem diferenciar maiúsculas.
    let (novas, repetidas, _) = gravar(&con, luz, &[achada("LINHA:123", d(2026, 12, 14), "10")], "x").unwrap();
    assert_eq!((novas, repetidas), (0, 1));
    // Na Lixeira a chave continua ocupada: a busca não recria a conta (Q-D6).
    let id: i64 = con.query_row("SELECT id FROM despesas_lancamentos WHERE chave_origem = 'linha:123'", [], |r| r.get(0)).unwrap();
    lixeira::excluir(&con, "despesas_lancamentos", &[id]).unwrap();
    assert_eq!(gravar(&con, luz, &[achada("linha:123", d(2026, 12, 14), "10")], "x").unwrap().0, 0);
    // Única por item, não no banco todo.
    assert_eq!(gravar(&con, agua, &[achada("linha:123", d(2026, 12, 14), "10")], "x").unwrap().0, 1);

    // Lançamento à mão: com código de barras, 'linha:' (a busca não duplica depois); sem, 'manual:<GUID>'.
    let mut c = conta(luz, "2026-12-20", "50");
    let sem_codigo = salvar_conta(&con, c.clone()).unwrap();
    let k = chave(&con, sem_codigo);
    assert!(k.starts_with("manual:") && k.len() == 7 + 32 && k[7..].chars().all(|c| c.is_ascii_hexdigit()), "{k}");
    c.linha_digitavel = LINHA_A.into();
    let com_codigo = salvar_conta(&con, c.clone()).unwrap();
    assert_eq!(chave(&con, com_codigo), format!("linha:{}", texto::digitos(LINHA_A)));
    // O mesmo código de novo ('Lançar de novo mesmo assim'): não quebra a chave única.
    let repetida = salvar_conta(&con, c.clone()).unwrap();
    assert!(chave(&con, repetida).starts_with("manual:"));
    assert_eq!(conta_repetida(&con, luz, LINHA_A, 0).unwrap().map(|d| d.len()), Some(10));
    assert_eq!(conta_repetida(&con, agua, LINHA_A, 0).unwrap(), None);

    // Editar o código de barras troca a identidade se ela estiver livre; se não, mantém a antiga.
    let mut e = conta(luz, "2026-12-20", "50");
    e.id = sem_codigo;
    e.linha_digitavel = LINHA_B.into();
    salvar_conta(&con, e.clone()).unwrap();
    assert_eq!(chave(&con, sem_codigo), format!("linha:{}", texto::digitos(LINHA_B)));
    e.id = repetida;
    salvar_conta(&con, e).unwrap();
    assert!(chave(&con, repetida).starts_with("manual:"));

    // Conta vinda da busca, completada à mão com o código: a chave 'arquivo:' fica, senão a próxima
    // busca recriaria a mesma conta a partir do mesmo PDF.
    let pendente: i64 = con.query_row("SELECT id FROM despesas_lancamentos WHERE chave_origem = 'arquivo:boleto.pdf'", [], |r| r.get(0)).unwrap();
    let completa = Conta { id: pendente, linha_digitavel: "75691.12345 01234.567890 12345.678901 4 16620000010000".into(), ..conta(luz, "2026-12-16", "100") };
    salvar_conta(&con, completa).unwrap();
    assert_eq!(chave(&con, pendente), "arquivo:boleto.pdf");
    assert_eq!(gravar(&con, luz, &[achada("arquivo:boleto.pdf", d(2026, 12, 1), "0")], "x").unwrap().0, 0);
}

#[test]
fn regra_3_mes_da_conta_ate_o_dia_10_e_o_mes_anterior_para_todos() {
    assert_eq!(competencia_de(d(2026, 12, 10)), "2026-11");
    assert_eq!(competencia_de(d(2026, 12, 11)), "2026-12");
    assert_eq!(competencia_de(d(2027, 1, 5)), "2026-12");
    assert_eq!(competencia_de(d(2026, 3, 1)), "2026-02");
    let con = db::banco_de_teste();
    let id = novo_item(&con, item("Luz"));
    let c = salvar_conta(&con, conta(id, "2026-12-05", "1")).unwrap();
    let comp: String = con.query_row("SELECT competencia FROM despesas_lancamentos WHERE id = ?1", [c], |r| r.get(0)).unwrap();
    assert_eq!(comp, "2026-11");
    gravar(&con, id, &[achada("linha:9", d(2026, 12, 8), "1")], "x").unwrap();
    let comp: String = con.query_row("SELECT competencia FROM despesas_lancamentos WHERE chave_origem = 'linha:9'", [], |r| r.get(0)).unwrap();
    assert_eq!(comp, "2026-11");
}

#[test]
fn regra_4_mes_digitado_e_exibido() {
    assert_eq!(ler_competencia("11/2026").as_deref(), Some("2026-11"));
    assert_eq!(ler_competencia("3/2026").as_deref(), Some("2026-03"));
    assert_eq!(ler_competencia("2026-03").as_deref(), Some("2026-03"));
    for t in ["", "13/2026", "11/26", "2026-3", "nov/2026", "00/2026"] {
        assert_eq!(ler_competencia(t), None, "{t}");
    }
    assert_eq!(competencia_formatada("2026-11", "2026-12-05"), "11/2026");
    assert_eq!(competencia_formatada("", "2026-12-05"), "12/2026");
    assert_eq!(competencia_formatada("lixo", "2026-12-05"), "12/2026");
    // Inválida ou vazia no lançamento: cai no cálculo pelo vencimento.
    let con = db::banco_de_teste();
    let id = novo_item(&con, item("Luz"));
    let c = salvar_conta(&con, Conta { competencia: "13/2026".into(), ..conta(id, "2026-12-20", "1") }).unwrap();
    let comp: String = con.query_row("SELECT competencia FROM despesas_lancamentos WHERE id = ?1", [c], |r| r.get(0)).unwrap();
    assert_eq!(comp, "2026-12");
}

#[test]
fn regra_5_ultima_conta_e_a_de_maior_vencimento_com_empate_pelo_maior_id() {
    let con = db::banco_de_teste();
    let id = novo_item(&con, item("Luz"));
    let a = salvar_conta(&con, conta(id, "2026-12-20", "1")).unwrap();
    let b = salvar_conta(&con, conta(id, "2026-12-20", "2")).unwrap();
    salvar_conta(&con, conta(id, "2026-11-20", "3")).unwrap();
    let l = carregar(&con, d(2026, 12, 9), &ajustes("")).unwrap();
    let ids: Vec<i64> = l[0].contas.iter().map(|c| c.id).collect();
    assert_eq!(&ids[..2], &[b, a]);
}

#[test]
fn regra_6_falta_a_conta_do_mes() {
    let hoje = d(2026, 12, 9);
    let ativo = item("Luz");
    let c = |competencia: &str, venc: &str| Conta { competencia: competencia.into(), vencimento: venc.into(), ..Default::default() };
    assert!(falta_conta(&ativo, None, hoje));
    assert!(falta_conta(&ativo, Some(&c("2026-11", "2026-12-05")), hoje));
    assert!(!falta_conta(&ativo, Some(&c("2026-12", "2026-12-05")), hoje));
    // Competência vazia: mês do vencimento.
    assert!(!falta_conta(&ativo, Some(&c("", "2026-12-05")), hoje));
    assert!(falta_conta(&ativo, Some(&c("", "2026-11-30")), hoje));
    // Inativos nunca faltam.
    assert!(!falta_conta(&Item { ativo: false, ..ativo }, None, hoje));
}

#[test]
fn regras_7_e_8_vencida_alerta_e_precedencia() {
    let hoje = d(2026, 12, 9);
    let c = |venc: &str, situacao: i64| Conta {
        vencimento: venc.into(),
        situacao,
        competencia: "2026-12".into(),
        valor: "1".into(),
        ..Default::default()
    };
    let s = |i: &Item, contas: &[Conta]| situacao_item(i, contas, falta_conta(i, contas.first(), hoje), hoje).texto;
    let ativo = item("Luz");
    let inativo = Item { ativo: false, ..item("Luz") };
    assert_eq!(s(&inativo, &[c("2026-12-01", 0)]), "Inativo");
    assert_eq!(s(&ativo, &[c("2026-12-20", 0), c("2026-12-04", 0)]), "Vencida há 5 dias");
    assert_eq!(s(&ativo, &[c("2026-12-01", 0), c("2026-12-04", 0)]), "2 contas vencidas");
    // Vencida antes de alerta; alerta (até hoje + 3) antes de 'falta a conta'.
    assert_eq!(s(&ativo, &[c("2026-12-09", 0)]), "Vence hoje");
    assert_eq!(s(&ativo, &[c("2026-12-12", 0)]), "Vence em 3 dias");
    assert_eq!(s(&ativo, &[c("2026-12-13", 0)]), "A pagar");
    let antiga = Conta { competencia: "2026-10".into(), ..c("2026-12-12", 0) };
    assert_eq!(s(&ativo, std::slice::from_ref(&antiga)), "Vence em 3 dias");
    assert_eq!(s(&ativo, &[Conta { situacao: 1, ..antiga }]), "Falta a conta");
    assert_eq!(s(&ativo, &[]), "Nenhuma conta ainda");
    assert_eq!(s(&ativo, &[c("2026-12-20", 0), c("2026-12-25", 0)]), "2 contas a pagar");
    assert_eq!(s(&ativo, &[c("2026-12-20", 1)]), "Paga");
    assert_eq!(s(&ativo, &[c("2026-12-20", 2), c("2026-11-20", 0)]), "Vencida há 19 dias");
    assert_eq!(s(&ativo, &[c("2026-12-20", 2)]), "Cancelada");
    // Pagas e canceladas nunca vencem.
    assert_eq!(s(&ativo, &[c("2026-12-01", 1)]), "Paga");
}

#[test]
fn regra_9_febraban_no_codigo_colado() {
    let l = febraban::ler(LINHA_A).unwrap();
    let r = lido(l.valor, l.vencimento, l.linha);
    assert_eq!(r.valor.as_deref(), Some("1325.41"));
    assert_eq!(r.vencimento.as_deref(), Some("2026-12-14"));
    assert_eq!(r.competencia.as_deref(), Some("2026-12"));
    let zerado = febraban::ler("75691.12345 01234.567890 12345.678901 2 09990000000000").unwrap();
    assert_eq!((zerado.valor, zerado.vencimento), (None, None));
}

#[test]
fn regra_10_mascara_de_arquivo_como_no_windows() {
    assert!(casa_mascara("Celesc Haras 11-2026.PDF", "celesc*haras*.pdf"));
    assert!(casa_mascara("fatura1.pdf", "fatura?.pdf"));
    assert!(!casa_mascara("xcelesc haras.pdf", "celesc*haras*.pdf"));
    assert!(!casa_mascara("celesc haras.pdf.txt", "celesc*haras*.pdf"));
    assert!(casa_mascara("a+b (1).pdf", "a+b (1).pdf"));
    assert_eq!(mascara_completa(" celesc*haras* "), "celesc*haras*.pdf");
    assert_eq!(mascara_completa("celesc*.PDF"), "celesc*.PDF");
}

#[test]
fn regra_10_busca_pela_pasta() {
    let pasta = pasta_temp("pasta");
    let a = pasta.join("Celesc Haras nov.pdf");
    gerar_pdf(&a, &[LINHA_A, "página de propaganda", LINHA_B]);
    let escaneado = pasta.join("CELESC HARAS escaneado.PDF");
    gerar_pdf(&escaneado, &["sem código de barras"]);
    let antigo = pasta.join("celesc haras antigo.pdf");
    gerar_pdf(&antigo, &[LINHA_A]);
    gerar_pdf(&pasta.join("outro.pdf"), &[LINHA_A]);
    std::fs::create_dir_all(pasta.join("sub")).unwrap();
    gerar_pdf(&pasta.join("sub").join("celesc haras sub.pdf"), &[LINHA_A]);
    mudar_data(&a, 2);
    mudar_data(&escaneado, 5);
    mudar_data(&antigo, 61);

    let i = Item { padrao_arquivo: "celesc*haras*".into(), ..item("CELESC — Haras") };
    let achadas = coletar_pasta(&i, &pasta, 60, SystemTime::now()).unwrap();
    let resumo: Vec<(String, String)> = achadas.iter().map(|e| (e.chave.clone(), dinheiro::para_banco(e.valor))).collect();
    assert_eq!(
        resumo,
        vec![
            // Do mais antigo ao mais novo; PDF sem linha vira conta pendente, zerada.
            ("arquivo:celesc haras escaneado.pdf".into(), "0".into()),
            (format!("linha:{}", texto::digitos(LINHA_A)), "1325.41".into()),
            (format!("linha:{}", texto::digitos(LINHA_B)), "200.00".into()),
        ]
    );
    // Sem vencimento no PDF: a data do arquivo.
    assert_eq!(achadas[0].vencimento, (Local::now() - Duration::days(5)).date_naive());
    assert_eq!(achadas[1].vencimento, d(2026, 12, 14));
    assert!(achadas.iter().all(|e| e.origem == ORIGEM_PASTA));
    assert!(coletar_pasta(&i, &pasta.join("sumiu"), 60, SystemTime::now()).unwrap_err().starts_with("A pasta"));
    std::fs::remove_dir_all(&pasta).unwrap();
}

fn mensagem(anexos: &[(&str, &[u8])]) -> Vec<u8> {
    let mut m = String::from(
        "From: Generation <cobranca@generation.com.br>\r\nTo: loja@exemplo.com\r\nSubject: Fatura\r\n\
         Date: Fri, 04 Dec 2026 10:00:00 -0300\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
         --b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSegue a fatura.\r\n",
    );
    for (nome, dados) in anexos {
        let b64 = STANDARD.encode(dados);
        let linhas: Vec<&str> = b64.as_bytes().chunks(76).map(|c| std::str::from_utf8(c).unwrap()).collect();
        m += &format!(
            "--b\r\nContent-Type: application/pdf; name=\"{nome}\"\r\nContent-Disposition: attachment; filename=\"{nome}\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{}\r\n",
            linhas.join("\r\n")
        );
    }
    m += "--b--\r\n";
    m.into_bytes()
}

#[test]
fn regra_11_anexos_do_email_salvos_sem_sobrescrever_e_lidos() {
    let pasta = pasta_temp("email");
    let pdf_ok = pasta.join("ok.pdf");
    gerar_pdf(&pdf_ok, &[LINHA_A]);
    let pdf_sem = pasta.join("sem.pdf");
    gerar_pdf(&pdf_sem, &["fatura só informativa"]);
    let (ok, sem) = (std::fs::read(&pdf_ok).unwrap(), std::fs::read(&pdf_sem).unwrap());
    let destino = pasta_anexos(pasta.to_str().unwrap(), "Boleto: Generation/2026");
    assert!(destino.ends_with(Path::new("Despesas").join("Boleto_ Generation_2026")));

    let bruto = mensagem(&[("Fatura.pdf", &ok), ("Detalhe:1.PDF", &sem), ("vazio.pdf", b""), ("nota.xml", b"<x/>")]);
    let contas = contas_da_mensagem(&bruto, 7, d(2026, 12, 1), &destino).unwrap();
    assert_eq!(contas.len(), 2);
    assert_eq!(contas[0].chave, format!("linha:{}", texto::digitos(LINHA_A)));
    assert_eq!(contas[0].caminho, destino.join("7-Fatura.pdf").display().to_string());
    // Sem linha: vencimento = data do e-mail; chave com UID e nome do anexo em minúsculas.
    assert_eq!(contas[1].chave, "email:7:detalhe:1.pdf");
    assert_eq!(contas[1].vencimento, d(2026, 12, 4));
    assert!(destino.join("7-Detalhe_1.PDF").exists());
    assert!(!destino.join("7-vazio.pdf").exists() && !destino.join("7-nota.xml").exists());
    // Sem sobrescrever: o arquivo que já existe fica como está.
    std::fs::write(destino.join("7-Fatura.pdf"), &sem).unwrap();
    let de_novo = contas_da_mensagem(&bruto, 7, d(2026, 12, 1), &destino).unwrap();
    assert!(de_novo[0].chave.starts_with("email:7:"));
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
fn regra_11_filtro_do_email() {
    let i = Item { email_remetente: " generation ".into(), email_assunto: "fatura \"mensal\"".into(), ..item("x") };
    assert_eq!(criterio_imap(&i, d(2026, 10, 10)), "SINCE 10-Oct-2026 FROM \"generation\" SUBJECT \"fatura \\\"mensal\\\"\"");
    let so_assunto = Item { email_assunto: "Conta de março".into(), ..item("x") };
    assert_eq!(criterio_imap(&so_assunto, d(2026, 1, 2)), "CHARSET UTF-8 SINCE 02-Jan-2026 SUBJECT \"Conta de março\"");
}

/// Servidor IMAP de mentira: anota os comandos e entrega `bruto` em cada FETCH.
fn imap_falso(uids: usize, bruto: Vec<u8>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = ouvinte.local_addr().unwrap().port();
    let comandos = Arc::new(Mutex::new(Vec::new()));
    let anotados = comandos.clone();
    std::thread::spawn(move || {
        let (s, _) = ouvinte.accept().unwrap();
        let mut w = s.try_clone().unwrap();
        w.write_all(b"* OK falso pronto\r\n").unwrap();
        for linha in BufReader::new(s).lines().map_while(Result::ok) {
            anotados.lock().unwrap().push(linha.clone());
            let (tag, resto) = linha.split_once(' ').unwrap_or((&linha, ""));
            let cmd = resto.to_uppercase();
            let mut r: Vec<u8> = Vec::new();
            if cmd.starts_with("CAPABILITY") {
                r.extend(b"* CAPABILITY IMAP4rev1\r\n");
            } else if cmd.starts_with("EXAMINE") {
                r.extend(format!("* {uids} EXISTS\r\n* FLAGS (\\Seen)\r\n").as_bytes());
            } else if cmd.starts_with("UID SEARCH") {
                let lista: Vec<String> = (1..=uids).map(|u| u.to_string()).collect();
                r.extend(format!("* SEARCH {}\r\n", lista.join(" ")).as_bytes());
            } else if cmd.starts_with("UID FETCH") {
                let uid = resto.split_whitespace().nth(2).unwrap();
                r.extend(format!("* 1 FETCH (UID {uid} INTERNALDATE \"04-Dec-2026 10:00:00 -0300\" BODY[] {{{}}}\r\n", bruto.len()).as_bytes());
                r.extend(&bruto);
                r.extend(b")\r\n");
            } else if cmd.starts_with("LOGOUT") {
                r.extend(b"* BYE\r\n");
            }
            r.extend(format!("{tag} OK feito\r\n").as_bytes());
            if w.write_all(&r).is_err() || cmd.starts_with("LOGOUT") {
                break;
            }
        }
    });
    (porta, comandos)
}

#[test]
fn regra_11_busca_por_email_so_le_a_caixa_de_entrada_e_no_maximo_30() {
    let pasta = pasta_temp("imap");
    let pdf = pasta.join("ok.pdf");
    gerar_pdf(&pdf, &[LINHA_A]);
    let (porta, comandos) = imap_falso(35, mensagem(&[("Fatura.pdf", &std::fs::read(&pdf).unwrap())]));
    let mut aj = ajustes(pasta.to_str().unwrap());
    aj.imap = Imap { servidor: "127.0.0.1".into(), porta, ssl: false, usuario: "loja@exemplo.com".into(), senha: "x".into(), senha_ilegivel: false };
    let i = Item { email_remetente: "generation".into(), ..item("Boleto Generation") };
    let contas = coletar_email(&i, &aj, d(2026, 12, 9)).unwrap();
    assert_eq!(contas.len(), 30);
    let cmds = comandos.lock().unwrap().join("\n").to_uppercase();
    assert!(cmds.contains("EXAMINE \"INBOX\"") || cmds.contains("EXAMINE INBOX"), "{cmds}");
    assert!(cmds.contains("UID SEARCH SINCE 10-OCT-2026 FROM \"GENERATION\""), "{cmds}");
    assert!(!cmds.contains(" SELECT ") && !cmds.contains("STORE") && !cmds.contains("EXPUNGE"), "{cmds}");
    // Do mais recente para trás: o UID 35 primeiro, o 6 por último; do 5 para baixo fica de fora.
    let fetches: Vec<&str> = cmds.lines().filter(|l| l.contains("UID FETCH")).collect();
    assert_eq!(fetches.len(), 30);
    assert!(fetches[0].contains("UID FETCH 35 ") && fetches[29].contains("UID FETCH 6 "), "{fetches:?}");
    assert!(fetches.iter().all(|f| f.contains("BODY.PEEK[]")));
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
fn regra_13_extrair_do_site() {
    let hoje = d(2026, 12, 9);
    let raiz = serde_json::json!({});
    let html = format!("<html><b>Linha:</b> <span>{LINHA_A}</span><p>{LINHA_A}</p><div>{}</div></html>", LINHA_B.replace(' ', "&nbsp;"));
    let r = extrair(&html, &raiz, hoje).unwrap();
    assert_eq!(r.len(), 2, "sem repetir a mesma linha");
    assert_eq!((r[1].valor, r[1].vencimento, r[1].origem), (dinheiro::ler_banco("200.00"), d(2026, 12, 15), ORIGEM_PORTAL));

    let regras = serde_json::json!({ "regexValor": "Valor[^0-9]*([\\d.,]+)", "regexVencimento": "VENCIMENTO[^0-9]*(\\d{2}/\\d{2}/\\d{4})" });
    let r = extrair("<p>Valor: R$ 1.234,56</p><p>Vencimento: <b>15/12/2026</b></p>", &regras, hoje).unwrap();
    assert_eq!(r[0].chave, "portal:2026-12-15:1234.56");
    let iso = serde_json::json!({ "regexVencimento": "vence (\\S+)" });
    assert_eq!(extrair("vence 2026-12-20", &iso, hoje).unwrap()[0].chave, "portal:2026-12-20:0");
    // Data que não se lê: hoje.
    assert_eq!(extrair("vence amanhã", &iso, hoje).unwrap()[0].vencimento, hoje);
    // Sem nada: não lança.
    assert!(extrair("<p>nada aqui</p>", &regras, hoje).unwrap().is_empty());
    let propria = serde_json::json!({ "regexLinha": "codigo: ([\\d .]+)" });
    assert_eq!(extrair(&format!("CODIGO: {LINHA_B}"), &propria, hoje).unwrap().len(), 1);
    assert!(extrair("x", &serde_json::json!({ "regexValor": "(" }), hoje).unwrap_err().starts_with("O roteiro deste item tem um erro na regra"));
}

#[test]
fn regra_13_roteiro_validado_ao_salvar() {
    assert_eq!(validar_roteiro("{\n \"url\": \"https://a\",\n x }").unwrap_err(), "O roteiro tem um erro perto da linha 3.");
    assert_eq!(validar_roteiro("{\"passos\": []}").unwrap_err(), "O roteiro precisa de pelo menos um endereço de site.");
    assert_eq!(
        validar_roteiro("{\"passos\": [{\"url\": \"https://a\"}, {\"metodo\": \"GET\"}]}").unwrap_err(),
        "O roteiro precisa de pelo menos um endereço de site."
    );
    assert!(validar_roteiro("{\"url\": \"https://a\", \"regexValor\": \"(?<=x)1\"}").unwrap_err().starts_with("O roteiro deste item tem um erro na regra"));
    assert!(validar_roteiro("{\"url\": \"https://a\"}").is_ok());
    let con = db::banco_de_teste();
    let i = Item { metodo: 3, config_http: "{".into(), ..item("Semasa") };
    assert!(salvar_item(&con, i, None).unwrap_err().starts_with("O roteiro tem um erro"));
}

/// Servidor HTTP de mentira: uma resposta por conexão (Connection: close); anota os pedidos.
fn http_falso(respostas: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", ouvinte.local_addr().unwrap());
    let pedidos = Arc::new(Mutex::new(Vec::new()));
    let anotados = pedidos.clone();
    std::thread::spawn(move || {
        for resposta in respostas {
            let (mut s, _) = ouvinte.accept().unwrap();
            let mut lido = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                lido.extend(&buf[..n]);
                let t = String::from_utf8_lossy(&lido).to_string();
                let completo = t.find("\r\n\r\n").is_some_and(|fim| {
                    let tamanho = t
                        .lines()
                        .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                        .unwrap_or(0);
                    lido.len() >= fim + 4 + tamanho
                });
                if completo || n == 0 {
                    break;
                }
            }
            anotados.lock().unwrap().push(String::from_utf8_lossy(&lido).to_string());
            let _ = s.write_all(resposta.as_bytes());
        }
    });
    (base, pedidos)
}

#[test]
fn regra_13_passos_com_cookies_campos_e_marcadores() {
    let html = format!("<html><body><td>Linha digitável</td><td>{LINHA_A}</td></body></html>");
    let (base, pedidos) = http_falso(vec![
        "HTTP/1.1 200 OK\r\nSet-Cookie: sessao=abc; Path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into(),
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len()),
    ]);
    let roteiro = serde_json::json!({
        "passos": [
            { "url": format!("{base}/login"), "campos": { "usuario": "{login}", "senha": "{senha}", "doc": "{documento}" } },
            { "metodo": "get", "url": format!("{base}/via?uc={{identificador}}&ano={{ano}}&mes={{mes}}") }
        ],
        "cabecalhos": { "Referer": "https://portal/" }
    });
    let i = Item {
        metodo: 3,
        login: "joao".into(),
        identificador: "123".into(),
        documento: "12.345.678/0001-90".into(),
        config_http: roteiro.to_string(),
        ..item("Semasa")
    };
    let r = tauri::async_runtime::block_on(coletar_http(&i, "s3nha", d(2026, 12, 9))).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].chave, format!("linha:{}", texto::digitos(LINHA_A)));
    let p = pedidos.lock().unwrap();
    assert!(p[0].starts_with("POST /login"), "{}", p[0]);
    for campo in ["usuario=joao", "senha=s3nha", "doc=12345678000190"] {
        assert!(p[0].contains(campo), "{campo}: {}", p[0]);
    }
    assert!(p[0].contains(crate::comum::http::AGENTE) && p[0].to_lowercase().contains("referer: https://portal/"));
    assert!(p[1].starts_with("GET /via?uc=123&ano=2026&mes=12"), "{}", p[1]);
    assert!(p[1].to_lowercase().contains("cookie: sessao=abc"), "cookies entre passos: {}", p[1]);
}

#[test]
fn regra_13_resposta_nao_2xx_e_falha() {
    let (base, _) = http_falso(vec!["HTTP/1.1 500 Erro\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()]);
    let i = Item { metodo: 3, config_http: serde_json::json!({ "url": format!("{base}/x") }).to_string(), ..item("Semasa") };
    let e = tauri::async_runtime::block_on(coletar_http(&i, "", d(2026, 12, 9))).unwrap_err();
    assert!(e.starts_with("Não conseguimos falar com o site da empresa"), "{e}");
    let ruim = Item { config_http: "{x".into(), ..i };
    assert!(tauri::async_runtime::block_on(coletar_http(&ruim, "", d(2026, 12, 9))).unwrap_err().starts_with("O roteiro deste item tem erro."));
}

#[test]
fn regra_15_resultado_por_item_e_registro_da_ultima_busca() {
    let con = db::banco_de_teste();
    let i = Item { metodo: 3, config_http: "{\"url\": \"https://a\"}".into(), ..item("Semasa") };
    let id = novo_item(&con, i.clone());
    let i = Item { id, ..i };
    let aj = ajustes("");
    let achadas = vec![achada("linha:1", d(2026, 12, 14), "10"), achada("arquivo:x.pdf", d(2026, 12, 1), "0")];
    let r = registrar_busca(&con, &i, &aj, Ok(achadas.clone())).unwrap();
    assert_eq!((r.tipo, r.frase.as_str(), r.novas, r.completar.len()), ("novas", "2 contas novas", 2, 1));
    let r = registrar_busca(&con, &i, &aj, Ok(achadas)).unwrap();
    assert_eq!((r.tipo, r.frase.as_str(), r.repetidas), ("nada", "Nada novo: as contas encontradas já estavam registradas.", 2));
    let r = registrar_busca(&con, &i, &aj, Ok(Vec::new())).unwrap();
    assert_eq!(r.frase, "Nenhuma conta nova. O site não mostrou nenhuma conta.");
    let r = registrar_busca(&con, &i, &aj, Err(erro::com_detalhes("O provedor recusou o e-mail ou a senha.", "NO"))).unwrap();
    assert_eq!((r.tipo, r.corrigir), ("erro", Some(Corrigir { onde: "ajustes", botao: "Corrigir senha" })));
    let (resultado, falhou): (String, i64) =
        con.query_row("SELECT busca_resultado, busca_erro FROM despesas WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((resultado.as_str(), falhou), ("O provedor recusou o e-mail ou a senha.", 1));

    // Só ativos com busca ligada entram em 'Buscar contas'.
    novo_item(&con, item("Manual"));
    novo_item(&con, Item { metodo: 1, ativo: false, ..item("Inativo") });
    let linhas = carregar(&con, d(2026, 12, 9), &aj).unwrap();
    assert_eq!(automatizaveis(&linhas), vec![id]);
}

#[test]
fn busca_parada_tem_motivo_e_saida() {
    let pasta = pasta_temp("motivo");
    let m = |i: &Item, aj: &Ajustes| motivo_indisponivel(i, aj, pasta_existe(aj)).map(|(f, c)| (f, c.onde, c.botao));
    let pela_pasta = Item { metodo: 1, padrao_arquivo: "celesc*".into(), ..item("Luz") };
    assert_eq!(m(&pela_pasta, &ajustes("")).unwrap().0, "Falta escolher a pasta onde você salva as 2ª vias.");
    assert_eq!(m(&pela_pasta, &ajustes("Z:\\nao\\existe")).unwrap().2, "Escolher outra pasta");
    assert_eq!(m(&pela_pasta, &ajustes(pasta.to_str().unwrap())), None);
    let sem_mascara = Item { padrao_arquivo: " ".into(), ..pela_pasta };
    assert_eq!(m(&sem_mascara, &ajustes(pasta.to_str().unwrap())).unwrap().1, "item");

    let pelo_email = Item { metodo: 2, email_assunto: "fatura".into(), ..item("Claro") };
    let mut aj = ajustes(pasta.to_str().unwrap());
    assert_eq!(m(&pelo_email, &aj).unwrap().0, "Falta informar o e-mail onde as contas chegam.");
    aj.imap.senha_ilegivel = true;
    assert_eq!(m(&pelo_email, &aj).unwrap().0, "A senha do e-mail foi salva em outro computador. Digite de novo.");
    aj.imap = Imap { servidor: "imap.gmail.com".into(), porta: 993, ssl: true, usuario: "a@b".into(), senha: "x".into(), senha_ilegivel: false };
    assert_eq!(m(&pelo_email, &aj), None);
    assert_eq!(m(&Item { email_assunto: String::new(), ..pelo_email.clone() }, &aj).unwrap().0, "Falta dizer qual e-mail traz esta conta.");
    aj.pasta.clear();
    assert_eq!(m(&pelo_email, &aj).unwrap().0, "Falta escolher a pasta onde os PDFs dos e-mails serão guardados.");
    assert_eq!(m(&Item { metodo: 3, ..item("Site") }, &aj).unwrap().2, "Trocar forma");
    assert_eq!(m(&item("Manual"), &aj).unwrap().0, "Este item não chega sozinho.");
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
fn regra_16_senha_cifrada_e_nunca_apagada_ao_salvar_outra_coisa() {
    let con = db::banco_de_teste();
    let id = salvar_item(&con, item("Celesc"), Some("s3nha".into())).unwrap();
    let guardada = |con: &Connection| con.query_row("SELECT senha FROM despesas WHERE id = ?1", [id], |r| r.get::<_, String>(0)).unwrap();
    let primeira = guardada(&con);
    assert!(primeira.starts_with("dpapi:"));
    assert_eq!(segredo::revelar(&primeira).texto, "s3nha");
    salvar_item(&con, Item { id, login: "joao".into(), ..item("Celesc") }, None).unwrap();
    salvar_item(&con, Item { id, ..item("Celesc") }, Some(String::new())).unwrap();
    assert_eq!(guardada(&con), primeira);
    let aj = ajustes("");
    assert_eq!(carregar(&con, d(2026, 12, 9), &aj).unwrap()[0].senha, "sim");
    // A senha nunca vai para a tela.
    let json = serde_json::to_string(&carregar(&con, d(2026, 12, 9), &aj).unwrap()).unwrap();
    assert!(!json.contains("dpapi:") && !json.contains("s3nha"));
    con.execute("UPDATE despesas SET senha = 'dpapi:AQIDBA==' WHERE id = ?1", [id]).unwrap();
    assert_eq!(carregar(&con, d(2026, 12, 9), &aj).unwrap()[0].senha, "ilegivel");
}

#[test]
fn regras_17_e_18_so_digitos_valor_invariante_e_datas_iso() {
    let con = db::banco_de_teste();
    let id = novo_item(&con, Item { documento: "123.456.789-09".into(), ..item("Luz") });
    let doc: String = con.query_row("SELECT documento FROM despesas WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    assert_eq!(doc, "12345678909");
    let c = salvar_conta(&con, Conta { linha_digitavel: LINHA_A.into(), ..conta(id, "2026-12-14", "1325.41") }).unwrap();
    let (linha, valor, venc, quando): (String, String, String, String) = con
        .query_row("SELECT linha_digitavel, valor, vencimento, coletado_em FROM despesas_lancamentos WHERE id = ?1", [c], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap();
    assert_eq!((linha.len(), valor.as_str(), venc.as_str()), (47, "1325.41", "2026-12-14"));
    assert!(NaiveDateTime::parse_from_str(&quando, "%Y-%m-%d %H:%M:%S").is_ok(), "{quando}");
    assert!(salvar_conta(&con, conta(id, "2026-12-14", "0")).is_ok(), "zero é permitido");
    assert_eq!(salvar_conta(&con, conta(id, "2026-12-14", "-1")).unwrap_err(), "Digite o valor em reais, por exemplo 189,90.");
    assert_eq!(salvar_conta(&con, conta(id, "2026-12-14", "1,5")).unwrap_err(), "Digite o valor em reais, por exemplo 189,90.");
    assert_eq!(salvar_conta(&con, conta(id, "14/12/2026", "1")).unwrap_err(), "Digite o vencimento como dd/mm/aaaa.");
}

#[test]
fn regra_19_vencimento_sugerido() {
    assert_eq!(vencimento_sugerido(15, d(2026, 12, 9)), d(2026, 12, 15));
    assert_eq!(vencimento_sugerido(9, d(2026, 12, 9)), d(2026, 12, 9));
    assert_eq!(vencimento_sugerido(5, d(2026, 12, 9)), d(2027, 1, 5));
    assert_eq!(vencimento_sugerido(31, d(2026, 2, 10)), d(2026, 2, 28));
    assert_eq!(vencimento_sugerido(30, d(2026, 1, 31)), d(2026, 2, 28));
    assert_eq!(vencimento_sugerido(0, d(2026, 12, 9)), d(2026, 12, 9));
    assert_eq!(vencimento_sugerido(32, d(2026, 12, 9)), d(2026, 12, 9));
}

#[test]
fn regra_20_ler_pdf_no_lancamento_e_lancar_varias() {
    let pasta = pasta_temp("lancar");
    let dois = pasta.join("dois.pdf");
    gerar_pdf(&dois, &[LINHA_A, LINHA_B]);
    let lidas = ler_pdf(&dois);
    assert_eq!(lidas.len(), 2);
    assert_eq!(
        lidas[0],
        Lido { valor: Some("1325.41".into()), vencimento: Some("2026-12-14".into()), linha: texto::digitos(LINHA_A), competencia: Some("2026-12".into()) }
    );
    let escaneado = pasta.join("foto.pdf");
    gerar_pdf(&escaneado, &["sem código"]);
    assert!(ler_pdf(&escaneado).is_empty());
    assert!(ler_pdf(&pasta.join("sumiu.pdf")).is_empty());

    let con = db::banco_de_teste();
    let id = novo_item(&con, item("Luz"));
    assert_eq!(lancar_varias(&con, id, &lidas, dois.to_str().unwrap()).unwrap(), (2, 0));
    assert_eq!(lancar_varias(&con, id, &lidas, dois.to_str().unwrap()).unwrap(), (0, 2));
    // Boleto sem vencimento na linha não some do 'Lançar os N': fica com a data do arquivo.
    let sem_venc = Lido { vencimento: None, linha: "1".into(), ..lidas[0].clone() };
    assert_eq!(lancar_varias(&con, id, &[sem_venc], dois.to_str().unwrap()).unwrap(), (1, 0));
    let venc: String = con.query_row("SELECT vencimento FROM despesas_lancamentos WHERE chave_origem = 'linha:1'", [], |r| r.get(0)).unwrap();
    assert_eq!(venc, datas::iso(datas::hoje()));
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
fn regra_21_excluir_item_leva_as_contas_e_restaurar_traz_so_as_que_foram_junto() {
    let con = db::banco_de_teste();
    let id = novo_item(&con, item("Luz"));
    let fica = salvar_conta(&con, conta(id, "2026-12-01", "10")).unwrap();
    let antes = salvar_conta(&con, conta(id, "2026-11-01", "20")).unwrap();
    lixeira::excluir(&con, "despesas_lancamentos", &[antes]).unwrap();
    std::thread::sleep(Espera::from_millis(5));
    lixeira::excluir(&con, "despesas", &[id]).unwrap();
    let hoje = d(2026, 12, 9);
    assert!(carregar(&con, hoje, &ajustes("")).unwrap().is_empty());
    assert!(pendencias(&con, hoje).unwrap().is_empty());
    lixeira::restaurar(&con, "despesas", &[id]).unwrap();
    let l = carregar(&con, hoje, &ajustes("")).unwrap();
    assert_eq!(l[0].contas.iter().map(|c| c.id).collect::<Vec<_>>(), vec![fica]);
}

#[test]
fn regra_22_catalogo_inicial_uma_vez_e_so_com_a_tabela_vazia() {
    let con = db::banco_de_teste();
    catalogo::semear_se_necessario(&con).unwrap();
    let l = carregar(&con, d(2026, 12, 9), &ajustes("")).unwrap();
    assert_eq!(l.len(), 25);
    assert_eq!(l.iter().map(|x| x.item.ordem).collect::<Vec<_>>(), (1..=25).collect::<Vec<_>>());
    assert!(l.iter().all(|x| x.item.ativo && x.item.metodo == 0 && x.senha == "nao"));
    assert!(l.iter().all(|x| x.item.documento.is_empty() && x.item.identificador.is_empty() && x.item.login.is_empty()));
    assert_eq!(l[0].item.nome, "SEMASA — Lojão");
    // Excluídos não voltam.
    con.execute("DELETE FROM despesas", []).unwrap();
    catalogo::semear_se_necessario(&con).unwrap();
    assert_eq!(con.query_row("SELECT COUNT(*) FROM despesas", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    // Já há itens (sem a marca): não mexe, só marca.
    let outro = db::banco_de_teste();
    novo_item(&outro, item("Meu item"));
    catalogo::semear_se_necessario(&outro).unwrap();
    assert_eq!(outro.query_row("SELECT COUNT(*) FROM despesas", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(config::obter(&outro, catalogo::CHAVE_SEMEADO), "1");
}

#[test]
fn regra_23_ordem_do_relatorio_depois_nome_e_item_novo_no_fim() {
    let con = db::banco_de_teste();
    con.execute_batch("INSERT INTO despesas (nome, ordem) VALUES ('B', 2), ('Z', 1), ('A', 1)").unwrap();
    let id = novo_item(&con, item("Novo"));
    let l = carregar(&con, d(2026, 12, 9), &ajustes("")).unwrap();
    assert_eq!(l.iter().map(|x| x.item.nome.as_str()).collect::<Vec<_>>(), vec!["A", "Z", "B", "Novo"]);
    assert_eq!(l.iter().find(|x| x.item.id == id).unwrap().item.ordem, 3);
}

#[test]
fn regra_24_pesquisa_sobre_o_item_e_a_ultima_conta() {
    let con = db::banco_de_teste();
    let id = novo_item(&con, Item { fornecedor: "Celesc".into(), identificador: "UC 998".into(), observacoes: "Pelo CNPJ".into(), ..item("Luz — Loja") });
    salvar_conta(&con, conta(id, "2026-11-14", "99")).unwrap();
    salvar_conta(&con, conta(id, "2026-12-14", "1234.5")).unwrap();
    let l = carregar(&con, d(2026, 12, 9), &ajustes("")).unwrap();
    let p = l[0].pesquisa.as_str();
    for t in ["luz loja", "celesc", "pelo site", "998", "cnpj", "1234,50", "1.234,50", "14/12/2026"] {
        assert!(texto::casa(&[p], t), "{t} em {p}");
    }
    assert!(!texto::casa(&[p], "14/11/2026"));
}

#[test]
fn pendencias_do_inicio() {
    let con = db::banco_de_teste();
    con.execute_batch(
        "INSERT INTO despesas (id, nome, ativo, metodo_coleta, config_http, busca_erro) VALUES
            (1, 'Luz', 1, 0, '', 0), (2, 'Água', 1, 0, '', 0), (3, 'Inativo', 0, 0, '', 0),
            (4, 'Pela pasta', 1, 1, '', 0), (5, 'Site', 1, 3, '{\"url\":\"https://a\"}', 1);
         INSERT INTO despesas_lancamentos (despesa_id, competencia, vencimento, valor, linha_digitavel, situacao, chave_origem) VALUES
            (1, '', '2026-12-01', '80', '', 0, 'a'), (1, '', '2026-12-12', '20', '', 0, 'b'), (1, '', '2026-12-01', '5', '', 1, 'c'),
            (2, '', '2026-12-01', '33', '', 0, 'd'), (3, '', '2026-12-01', '50', '', 0, 'e'),
            (5, '2026-12', '2026-12-20', '0', '', 0, 'arquivo:x.pdf');
         UPDATE despesas SET excluido_em = '2026-12-09 10:00:00.000' WHERE id = 2;",
    )
    .unwrap();
    let p = pendencias(&con, d(2026, 12, 9)).unwrap();
    let f: Vec<(&str, Option<&str>, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.valor.as_deref(), p.filtro.as_deref())).collect();
    assert_eq!(
        f,
        vec![
            ("1 conta vencida", Some("R$ 80,00"), Some("vencidas")),
            ("1 conta vence em até 3 dias", Some("R$ 20,00"), Some("vencendo")),
            ("Falta 1 conta deste mês", None, Some("faltam")),
            ("1 conta sem valor para completar", None, Some("completar")),
            ("1 item não está sendo buscado", None, Some("atencao")),
            ("1 item falhou na última busca", None, Some("atencao")),
        ]
    );
    let l = carregar(&con, d(2026, 12, 9), &ajustes("")).unwrap();
    let site = l.iter().find(|x| x.item.id == 5).unwrap();
    assert_eq!((site.completar, site.situacao.texto.as_str()), (1, "Precisa completar"));
    assert!(site.contas[0].completar);
}

#[test]
fn regra_12_email_porta_993_e_ssl_por_padrao_e_ajustes_validados() {
    let con = db::banco_de_teste();
    let aj = Ajustes::carregar(&con);
    assert_eq!((aj.imap.porta, aj.imap.ssl, aj.dias), (993, true, DIAS_PADRAO));
    config::definir(&con, "despesas_imap_ssl", "0").unwrap();
    assert!(!Ajustes::carregar(&con).imap.ssl);
    let base = AjustesTela { dias: 60, porta: 993, ssl: true, ..Default::default() };
    assert_eq!(salvar_ajustes(&con, AjustesTela { dias: 6, ..base }, None, false).unwrap_err(), "Escolha de 7 a 730 dias.");
    let sumiu = AjustesTela { pasta: "Z:\\nao\\existe".into(), dias: 60, porta: 993, ..Default::default() };
    assert_eq!(salvar_ajustes(&con, sumiu, None, false).unwrap_err(), "Essa pasta não foi encontrada neste computador.");
    let pasta = pasta_temp("ajustes");
    let ok = AjustesTela { pasta: pasta.display().to_string(), dias: 90, porta: 993, ssl: true, servidor: "imap.gmail.com".into(), usuario: "a@b".into(), ..Default::default() };
    salvar_ajustes(&con, ok, Some("s".into()), false).unwrap();
    let aj = Ajustes::carregar(&con);
    assert_eq!((aj.dias, aj.imap.senha.as_str(), aj.imap.ssl), (90, "s", true));
    assert!(config::obter(&con, "despesas_imap_senha").starts_with("dpapi:"));
    std::fs::remove_dir_all(&pasta).unwrap();
}

