//! Testes das "Regras que não podem mudar" (spec 6.4) que dependem do banco.

use super::*;

fn dia(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// Parcela gravada direto no banco, como o programa antigo grava.
fn inserir_bruto(con: &Connection, cliente: &str, venc: &str, valor: &str, pct: &str, paga: i64, data: &str) -> i64 {
    con.execute(
        "INSERT INTO comissoes (nota_fiscal, cliente, vencimento, valor_parcela, percentual, paga, data_pagamento) VALUES ('23', ?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![cliente, venc, valor, pct, paga, data],
    )
    .unwrap();
    con.last_insert_rowid()
}

fn venda(valor: &str, qtd: u32) -> Venda {
    Venda {
        cliente: " ARMEIRO ".into(),
        nota_fiscal: "23".into(),
        ref_pedido: "SEM PEDIDO".into(),
        valor_nf: valor.into(),
        quantidade: qtd,
        primeiro_vencimento: "2026-12-10".into(),
        intervalo: 30,
        primeiro_boleto: "364-6".into(),
        percentual: "10".into(),
    }
}

fn estado(con: &Connection, id: i64) -> (bool, String) {
    con.query_row("SELECT paga, data_pagamento FROM comissoes WHERE id = ?1", [id], |r| Ok((r.get::<_, i64>(0)? != 0, r.get(1)?))).unwrap()
}

#[test]
fn regras_1_e_2_ordem_por_data_e_id_e_numero_de_todas() {
    let con = db::banco_de_teste();
    let b = inserir_bruto(&con, "B", "2026-05-01", "10", "10", 0, "");
    let a = inserir_bruto(&con, "A", "2026-04-02", "10", "10", 0, "");
    let c = inserir_bruto(&con, "C", "2026-05-01", "10", "10", 0, "");
    let x = inserir_bruto(&con, "X", "2026-01-01", "10", "10", 0, "");
    crate::lixeira::excluir(&con, "comissoes", &[x]).unwrap();
    let l = listar(&con).unwrap();
    assert_eq!(l.iter().map(|p| (p.id, p.numero)).collect::<Vec<_>>(), [(a, 1), (b, 2), (c, 3)]);
    // por_ids mantém a ordem e o Nº da lista inteira.
    assert_eq!(por_ids(&con, &[c, b]).unwrap().iter().map(|p| p.numero).collect::<Vec<_>>(), [2, 3]);
}

#[test]
fn regras_3_e_4_comissao_cheia_e_percentual_de_cada_parcela() {
    let con = db::banco_de_teste();
    inserir_bruto(&con, "A", "2026-01-01", "1325.41", "10", 0, "");
    inserir_bruto(&con, "B", "2026-01-02", "100", "15", 0, "");
    config::definir(&con, CHAVE_PERCENTUAL, "12").unwrap();
    let l = listar(&con).unwrap();
    assert_eq!(l[0].comissao, "132.541");
    assert_eq!(l[1].comissao, "15");
    assert_eq!(percentual_padrao(&con), Decimal::from(12));
    config::definir(&con, CHAVE_PERCENTUAL, "").unwrap();
    assert_eq!(percentual_padrao(&con), Decimal::TEN);
}

#[test]
fn regra_9_lancar_venda_com_venda_id() {
    let con = db::banco_de_teste();
    assert_eq!(lancar_venda(&con, &Venda { cliente: "  ".into(), ..venda("100", 2) }).unwrap_err(), "Digite o nome do cliente para salvar a venda.");
    assert_eq!(lancar_venda(&con, &venda("0", 2)).unwrap_err(), "Digite o valor total da nota (maior que zero).");
    assert!(lancar_venda(&con, &venda("100", 121)).is_err());
    assert!(lancar_venda(&con, &Venda { intervalo: 10, ..venda("100", 2) }).is_err());
    let ids = lancar_venda(&con, &venda("17230.40", 13)).unwrap();
    assert_eq!(ids.len(), 13);
    let l = listar(&con).unwrap();
    assert!(l.iter().all(|p| p.venda_id == Some(ids[0]) && !p.paga && p.data_pagamento.is_empty() && p.cliente == "ARMEIRO"));
    assert_eq!(l[12].valor_parcela, "1325.48");
    assert_eq!(l[12].numero_boleto, "365-8");
    assert_eq!(l.iter().map(|p| dinheiro::ler_banco(&p.valor_parcela)).sum::<Decimal>(), Decimal::from_str("17230.40").unwrap());
    // Uma venda à vista não junta com a anterior.
    let outra = lancar_venda(&con, &venda("50", 1)).unwrap();
    assert_eq!(mesma_venda(&con, outra[0]).unwrap().parcelas.len(), 1);
    assert_eq!(mesma_venda(&con, ids[3]).unwrap().parcelas.len(), 13);
    // Q-C5: a NF repetida só avisa.
    let nf = nf_lancada(&con, " 23 ").unwrap();
    assert_eq!((nf.parcelas.len(), nf.clientes.as_slice()), (14, &["ARMEIRO".to_string()][..]));
}

#[test]
fn regra_10_e_11_marcar_recebida_sem_data_e_q_c3_nao_toca_quem_ja_foi_pago() {
    let con = db::banco_de_teste();
    let a = inserir_bruto(&con, "A", "2026-01-01", "100", "10", 0, "");
    let b = inserir_bruto(&con, "B", "2026-01-02", "100", "10", 1, "2026-09-07");
    let c = inserir_bruto(&con, "C", "2026-01-03", "100", "10", 1, "");
    assert_eq!(marcar_recebida(&con, &[a, b, c]).unwrap(), [a]);
    assert_eq!(estado(&con, a), (true, String::new()));
    assert_eq!(estado(&con, b), (true, "2026-09-07".into()));
    // 'Já paguei o vendedor': data obrigatória e não sobrescreve a de quem já foi pago.
    assert!(pagar_vendedor(&con, &[a], "").is_err());
    assert_eq!(pagar_vendedor(&con, &[a, b], "2026-12-01").unwrap(), [a]);
    assert_eq!(estado(&con, b).1, "2026-09-07");
    // Desfazer pagamento: vendedor (só a data) e cliente (volta a A receber e apaga a data).
    assert_eq!(desfazer_pagamento(&con, &[a, c], false).unwrap(), [a]);
    assert_eq!(estado(&con, a), (true, String::new()));
    assert_eq!(desfazer_pagamento(&con, &[b], true).unwrap(), [b]);
    assert_eq!(estado(&con, b), (false, String::new()));
    // Desfazer do aviso devolve como estava; data só existe com paga = 1.
    restaurar_estado(&con, &[Estado { id: b, paga: true, data_pagamento: "2026-09-07".into() }, Estado { id: c, paga: false, data_pagamento: "2026-01-01".into() }]).unwrap();
    assert_eq!(estado(&con, b), (true, "2026-09-07".into()));
    assert_eq!(estado(&con, c), (false, String::new()));
}

fn correcao(id: i64) -> Correcao {
    Correcao {
        id,
        cliente: "NOVO".into(),
        nota_fiscal: "99".into(),
        numero_boleto: "1-1".into(),
        ref_pedido: "P".into(),
        valor_nf: "300".into(),
        vencimento: "2026-02-02".into(),
        parcela: "01/03".into(),
        valor_parcela: "100".into(),
        percentual: "12,5".into(),
        situacao: "a-receber".into(),
        data_pagamento: "2026-02-03".into(),
        aplicar: vec![],
    }
}

#[test]
fn q_c2_corrigir_parcela_nunca_preenche_a_data_sozinha() {
    let con = db::banco_de_teste();
    let ids = lancar_venda(&con, &venda("300", 3)).unwrap();
    // 'A receber' descarta a data digitada; 'Recebida' também (vai para o fechamento).
    salvar_parcela(&con, &correcao(ids[0])).unwrap();
    assert_eq!(estado(&con, ids[0]), (false, String::new()));
    salvar_parcela(&con, &Correcao { situacao: "recebida".into(), ..correcao(ids[0]) }).unwrap();
    assert_eq!(estado(&con, ids[0]), (true, String::new()));
    assert_eq!(
        salvar_parcela(&con, &Correcao { situacao: "paga".into(), data_pagamento: "".into(), ..correcao(ids[0]) }).unwrap_err(),
        "Digite a data do pagamento ao vendedor."
    );
    salvar_parcela(&con, &Correcao { situacao: "paga".into(), aplicar: ids.clone(), ..correcao(ids[0]) }).unwrap();
    assert_eq!(estado(&con, ids[0]), (true, "2026-02-03".into()));
    let l = listar(&con).unwrap();
    assert_eq!(l.iter().find(|p| p.id == ids[0]).unwrap().percentual, "12.5");
    // 'Aplicar a todas as parcelas desta venda' leva cliente, NF, pedido e valor da NF.
    assert!(l.iter().all(|p| p.cliente == "NOVO" && p.nota_fiscal == "99" && p.valor_nf == "300"));
    assert_eq!(l.iter().filter(|p| p.vencimento == "2026-02-02").count(), 1);
    // Validações em linha.
    assert_eq!(salvar_parcela(&con, &Correcao { cliente: " ".into(), ..correcao(ids[1]) }).unwrap_err(), "Digite o nome do cliente para salvar.");
    assert_eq!(salvar_parcela(&con, &Correcao { valor_parcela: "0".into(), ..correcao(ids[1]) }).unwrap_err(), "O valor da parcela precisa ser maior que zero.");
    assert!(salvar_parcela(&con, &Correcao { percentual: "101".into(), ..correcao(ids[1]) }).is_err());
}

#[test]
fn mesma_venda_sem_venda_id_sugere_mesma_nf_e_cliente() {
    let con = db::banco_de_teste();
    let a = inserir_bruto(&con, "ARMEIRO", "2026-01-01", "10", "10", 0, "");
    inserir_bruto(&con, "armeiro", "2026-02-01", "10", "10", 0, "");
    inserir_bruto(&con, "OUTRO", "2026-02-01", "10", "10", 0, "");
    let m = mesma_venda(&con, a).unwrap();
    assert!(!m.por_venda);
    assert_eq!(m.parcelas.len(), 2);
}

#[test]
fn regras_13_e_14_fechamento_registrar_e_desfazer() {
    let con = db::banco_de_teste();
    let hoje = dia(2026, 9, 7);
    let antiga = inserir_bruto(&con, "A", "2026-08-07", "100", "10", 1, "2026-08-08"); // já acertada
    let esquecida = inserir_bruto(&con, "B", "2026-07-01", "200", "10", 1, ""); // recebida de antes do período
    let antes_nao = inserir_bruto(&con, "C", "2026-07-02", "300", "10", 0, ""); // a receber de antes
    let periodo = inserir_bruto(&con, "D", "2026-08-20", "400", "10", 1, "");
    let periodo_nao = inserir_bruto(&con, "E", "2026-09-01", "500", "10", 0, "");
    inserir_bruto(&con, "F", "2026-09-08", "600", "10", 1, ""); // depois de 'até'
    let p = previa_fechamento(&con, None, None, hoje).unwrap();
    assert_eq!((p.de.as_str(), p.ate.as_str(), p.primeiro), ("2026-08-08", "2026-09-07", false));
    assert_eq!(p.ultimo_ate.as_deref(), Some("2026-08-07"));
    let c: Vec<(i64, bool)> = p.parcelas.iter().map(|c| (c.parcela.id, c.anterior)).collect();
    assert_eq!(c, [(esquecida, true), (antes_nao, true), (periodo, false), (periodo_nao, false)]);
    assert!(!c.iter().any(|x| x.0 == antiga));

    assert_eq!(registrar_fechamento(&con, &[esquecida, periodo, periodo_nao], "", &p.de, &p.ate).unwrap_err(), "Digite a data do pagamento ao vendedor.");
    let f = registrar_fechamento(&con, &[esquecida, periodo, periodo_nao], "2026-09-07", &p.de, &p.ate).unwrap();
    // A receber marcada à mão também vira recebida + data; as acertadas saem da lista.
    assert_eq!(estado(&con, periodo_nao), (true, "2026-09-07".into()));
    let depois = previa_fechamento(&con, None, None, hoje).unwrap();
    assert_eq!(depois.parcelas.iter().map(|c| c.parcela.id).collect::<Vec<_>>(), [antes_nao]);
    let fs = fechamentos(&con).unwrap();
    assert_eq!(fs.registrados.len(), 1);
    assert_eq!(fs.registrados[0].total, "110");
    // O pagamento antigo (sem registro) aparece só para consulta.
    assert_eq!(fs.por_data.iter().map(|d| (d.data.as_str(), d.quantidade)).collect::<Vec<_>>(), [("2026-08-08", 1)]);
    assert_eq!(pdfs::texto_fechamento(&por_ids(&con, &fs.registrados[0].ids).unwrap()).lines().last(), Some("\t\t\t\t\t\t\tSOMA:\tR$ 110,00"));

    // Uma parcela teve a data desfeita à mão antes: o desfazer do fechamento não mexe nela de novo.
    desfazer_pagamento(&con, &[periodo], false).unwrap();
    pagar_vendedor(&con, &[periodo], "2026-09-10").unwrap();
    assert_eq!(desfazer_fechamento(&con, f).unwrap(), 2);
    assert_eq!(estado(&con, esquecida), (true, String::new()));
    assert_eq!(estado(&con, periodo), (true, "2026-09-10".into()));
    assert!(fechamentos(&con).unwrap().registrados.is_empty());
    assert_eq!(desfazer_fechamento(&con, f).unwrap_err(), "Este fechamento já foi desfeito.");
}

#[test]
fn regra_12_primeiro_fechamento_sem_nenhuma_data() {
    let con = db::banco_de_teste();
    inserir_bruto(&con, "A", "2026-08-30", "100", "10", 1, "");
    let p = previa_fechamento(&con, None, None, dia(2026, 9, 7)).unwrap();
    assert!(p.primeiro);
    assert_eq!((p.de.as_str(), p.parcelas[0].anterior), ("2026-09-01", true));
    let p = previa_fechamento(&con, Some("2026-08-01"), Some("2026-08-31"), dia(2026, 9, 7)).unwrap();
    assert_eq!((p.de.as_str(), p.ate.as_str(), p.parcelas[0].anterior), ("2026-08-01", "2026-08-31", false));
}

#[test]
fn pendencias_do_inicio_sobre_todas_as_parcelas() {
    let con = db::banco_de_teste();
    let hoje = dia(2026, 12, 9);
    // 17.230,40 em 13 parcelas recebidas e sem data: comissão 1.723,04 sem arredondar por linha.
    for i in 0..13 {
        inserir_bruto(&con, "A", "2026-12-20", if i == 12 { "1325.48" } else { "1325.41" }, "10", 1, "");
    }
    // Último pagamento há mais de 35 dias.
    inserir_bruto(&con, "B", "2026-10-01", "999", "10", 1, "2026-10-05");
    // Recebida de antes do período sugerido (de = 02/10).
    inserir_bruto(&con, "C", "2026-09-01", "10", "10", 1, "");
    // Vencidas (3 × 0,05: soma 0,015 → R$ 0,02) e vencendo em 7 dias (inclui hoje e hoje + 7).
    for _ in 0..3 {
        inserir_bruto(&con, "D", "2026-12-01", "0.05", "10", 0, "");
    }
    inserir_bruto(&con, "E", "2026-12-09", "100", "10", 0, "");
    inserir_bruto(&con, "E", "2026-12-16", "100", "10", 0, "");
    inserir_bruto(&con, "E", "2026-12-17", "100", "10", 0, "");
    // Na Lixeira não conta.
    let x = inserir_bruto(&con, "X", "2026-01-01", "500", "10", 0, "");
    crate::lixeira::excluir(&con, "comissoes", &[x]).unwrap();
    // Pago há 40 dias, mas cobrindo vencimentos de até 30 dias atrás: ainda não está atrasado (spec 3.2).
    let so_pago_antes = db::banco_de_teste();
    inserir_bruto(&so_pago_antes, "B", "2026-11-09", "10", "10", 1, "2026-10-30");
    inserir_bruto(&so_pago_antes, "A", "2026-12-20", "10", "10", 1, "");
    assert!(!pendencias(&so_pago_antes, hoje).unwrap().iter().any(|p| p.frase.starts_with("Último fechamento")));
    let p = pendencias(&con, hoje).unwrap();
    let f: Vec<(&str, Option<&str>, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.valor.as_deref(), p.filtro.as_deref())).collect();
    assert_eq!(
        f,
        [
            ("A pagar ao vendedor · 14 parcelas", Some("R$ 1.724,04"), Some("a-pagar-vendedor")),
            ("Último fechamento cobriu até 01/10/2026", None, Some("fechar-mes")),
            ("1 parcela recebida de meses anteriores sem pagar o vendedor", None, Some("fechar-mes")),
            ("Parcelas vencidas: 3", Some("comissão R$ 0,02"), Some("vencidas")),
            ("Vencem em 7 dias: 2", Some("comissão R$ 20,00"), Some("vencendo")),
        ]
    );
}

#[test]
fn regra_18_sugestoes_de_cliente_sem_repetir() {
    let con = db::banco_de_teste();
    inserir_bruto(&con, "ARMEIRO", "2026-01-01", "1", "10", 0, "");
    con.execute("INSERT INTO clientes (codigo, razao_social, nome_fantasia) VALUES ('1', 'Armeiro', 'LOJA X')", []).unwrap();
    con.execute("INSERT INTO clientes (codigo, razao_social, nome_fantasia, excluido_em) VALUES ('2', 'NA LIXEIRA', '', 'x')", []).unwrap();
    let s: Vec<(String, &str)> = sugestoes(&con).unwrap().into_iter().map(|s| (s.nome, s.origem)).collect();
    assert_eq!(s, [("ARMEIRO".to_string(), "comissoes"), ("LOJA X".to_string(), "clientes")]);
}

#[test]
fn regra_27_migracao_aditiva_e_idempotente() {
    let con = db::banco_de_teste();
    let a = inserir_bruto(&con, "A", "2026-01-01", "10", "10", 1, "2026-02-02");
    migrar(&con).unwrap();
    migrar(&con).unwrap();
    let l = listar(&con).unwrap();
    assert_eq!((l[0].id, l[0].venda_id, l[0].data_pagamento.as_str()), (a, None, "2026-02-02"));
}

#[test]
fn regras_19_a_22_importar_planilha_de_varias_abas() {
    let con = db::banco_de_teste();
    let caminho = std::env::temp_dir().join(format!("ld7-comissoes-planilha-{}.xlsx", std::process::id()));
    std::fs::write(&caminho, include_bytes!("teste_planilha.xlsx")).unwrap();
    let c = caminho.to_str().unwrap();

    let p = planilha::previa(&con, c, None).unwrap();
    // Pré-seleciona a aba com tabela e o ano mais recente.
    assert_eq!(p.selecionadas, ["2026 (NOVA MILITAR)"]);
    let abas: Vec<(&str, bool, usize, usize)> = p.abas.iter().map(|a| (a.nome.as_str(), a.problema.is_none(), a.linhas, a.novas)).collect();
    assert_eq!(abas, [("2025", true, 2, 2), ("2026 (NOVA MILITAR)", true, 3, 2), ("Resumo", false, 0, 0)]);
    assert_eq!(p.abas[2].problema.as_deref(), Some(planilha::SEM_TABELA));
    assert_eq!((p.novas, p.resumo_nao.as_str()), (2, "1 sem data de vencimento"));
    assert_eq!(p.linhas.last().unwrap().motivo, "Sem data de vencimento (linha 6 do Excel)");

    let todas = vec!["2025".to_string(), "2026 (NOVA MILITAR)".to_string()];
    let p = planilha::previa(&con, c, Some(todas.clone())).unwrap();
    assert_eq!(p.novas, 3);
    assert!(p.linhas.iter().any(|l| l.motivo == "Repetida em outra aba (2025)"));
    // Prévia por vencimento.
    let vencs: Vec<&str> = p.linhas.iter().filter(|l| l.importar).map(|l| l.vencimento.as_str()).collect();
    assert_eq!(vencs, ["2025-05-05", "2026-08-10", "2026-09-10"]);

    let r = planilha::importar(&con, c, &todas).unwrap();
    assert_eq!(r.mensagem, "3 parcelas importadas das abas 2025 e 2026 (NOVA MILITAR). 2 não importadas: 1 repetida, 1 sem data de vencimento.");
    let l = listar(&con).unwrap();
    let resumo: Vec<(&str, &str, &str, &str, bool, &str)> =
        l.iter().map(|p| (p.parcela.as_str(), p.vencimento.as_str(), p.valor_parcela.as_str(), p.percentual.as_str(), p.paga, p.data_pagamento.as_str())).collect();
    assert_eq!(
        resumo,
        [
            ("UNICA", "2025-05-05", "120.5", "15", true, ""),
            ("01/02", "2026-08-10", "250", "10", true, "2026-09-07"),
            ("02/02", "2026-09-10", "250", "10", false, ""),
        ]
    );
    assert_eq!(l[1].ref_pedido, "10195140");
    assert!(l.iter().all(|p| p.venda_id.is_none()));

    // Importar de novo não duplica.
    let p = planilha::previa(&con, c, None).unwrap();
    assert_eq!(p.novas, 0);
    // 'Desfazer' da importação libera as chaves.
    let lancada = lancar_venda(&con, &venda("100", 1)).unwrap();
    let mut ids = r.ids.clone();
    ids.extend(&lancada);
    assert_eq!(em_lote(&con, &ids, SQL_DESFAZER_IMPORTACAO, None).unwrap(), r.ids);
    // A venda lançada não é apagada por engano.
    assert_eq!(listar(&con).unwrap().iter().map(|p| p.id).collect::<Vec<_>>(), lancada);
    std::fs::remove_file(&caminho).unwrap();
}
