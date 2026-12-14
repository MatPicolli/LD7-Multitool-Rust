//! Os 25 itens do relatório "DESPESAS LOJA", semeados uma vez (Despesas/CatalogoInicial.cs).
//! De propósito, nada de sigiloso aqui: nem senha, nem CPF/CNPJ, nem unidade consumidora, nem
//! link com token. Isso ficaria no repositório; o usuário preenche no item e fica só no dados.db.

use rusqlite::{Connection, params};

use crate::comum::config;

/// Marca que a carga já rodou (os itens não voltam depois de excluídos).
pub const CHAVE_SEMEADO: &str = "despesas_catalogo_semeado";

// Forma: 0 Portal, 1 Email, 2 Terceiro, 3 Telefone.
const ITENS: [(&str, &str, i64, &str, &str); 25] = [
    ("SEMASA — Lojão", "Semasa Itajaí", 0, "http://agencia.semasaitajai.com.br/Home/InfoSegundaVia",
        "Segunda via pela unidade consumidora — preencha a unidade em \"Identificador\"."),
    ("Condomínio Haras Rio do Ouro", "BRCondos", 0, "",
        "O boleto tem um link direto do BRCondos (ssl.brcondos.com.br/Bill/...). Cole esse link em \"Portal\": basta selecionar o mês no canto superior esquerdo e imprimir."),
    ("VIVO — José Bittencourt (fixo)", "Vivo", 3, "",
        "Ligar no 10315 e pedir a segunda via informando o CPF do titular; o boleto chega no e-mail. Também dá para tirar pelo aplicativo do celular (o PIN fica anotado no relatório de despesas)."),
    ("Cartão Arthur — Mastercard", "Mastercard", 2, "", "A Jane solicita direto com ele para pagamento."),
    ("FGTS — Lojão da 7", "Contabilidade", 1, "", "Chega todo mês junto com as folhas de pagamento. Se não vier, solicitar à contabilidade."),
    ("Boleto Generation", "Generation", 1, "", "Chega todo mês por e-mail."),
    ("VIVO — celulares Mateus, Ricardo e Arthur", "Vivo", 0, "https://www.vivo.com.br",
        "Entrar em \"login\" com o CPF do titular. Depois: Minhas contas (canto esquerdo) → Segunda via de conta → \"...\" → 2ª via detalhada."),
    ("VIVO — celulares Jane e Marlésio", "Vivo", 0, "https://www.vivo.com.br",
        "Entrar em \"login\" com o CPF do titular. Depois: Minhas contas (canto esquerdo) → Segunda via de conta → \"...\" → 2ª via detalhada."),
    ("EMBRATEL — José Bittencourt", "Embratel", 1, "http://fatura.embratel.net.br:9094/ebpp/ServBoletoSimplificado",
        "Vem por e-mail. O link da segunda via nem sempre imprime — conferir antes de depender dele."),
    ("Apartamento Ricardo", "—", 2, "", "A Jane pega direto com o Ricardo."),
    ("CLARO — Lojão da Sete (internet)", "Claro Residencial", 1, "https://minhaclaroresidencial.claro.com.br/login",
        "Sempre vem por e-mail. No portal, o acesso é pelo CNPJ da loja."),
    ("Redel — Arthur", "Redel", 2, "", "A Jane pega diretamente com ele."),
    ("Cassol — cartão", "Cassol", 2, "", "Chega pelo WhatsApp — a Jane que pega."),
    ("Cartão Ponto Frio", "Ponto Frio", 2, "", "A Jane que pega."),
    ("Cartão Marlésio — Visa Santander", "Santander", 2, "", "A Jane que pega."),
    ("Redel — Haras Rio do Ouro", "Redel", 2, "", "A Jane que pega."),
    ("Vuon — cartão Jane", "Vuon", 2, "", "A Jane que pega."),
    ("EMASA — Haras Rio do Ouro", "Emasa Balneário Camboriú", 0, "https://balneariocamboriu.jtech.com.br/",
        "Entrar em \"segunda via\" e informar a matrícula (campo \"Identificador\") e o CPF do titular."),
    ("CELESC — Haras", "Celesc", 0, "https://agenciaweb.celesc.com.br/AgenciaWeb/autenticar/loginCliente.do",
        "Acesso pela unidade consumidora (campo \"Identificador\") com CPF do titular, e-mail e senha."),
    ("CELESC — Lojão", "Celesc", 0, "https://agenciaweb.celesc.com.br/AgenciaWeb/autenticar/loginCliente.do",
        "Acesso pela unidade consumidora (campo \"Identificador\") com o CNPJ da loja, e-mail e senha."),
    ("DAS MEI — Militari", "Receita Federal", 0, "https://www8.receita.fazenda.gov.br/SimplesNacional/Aplicacoes/ATSPO/pgmei.app/Identificacao",
        "Informar o CNPJ → Emitir guia de pagamento (DAS) → selecionar o ano, marcar o mês no campo à esquerda, apurar valores e imprimir."),
    ("CLARO — Lojão da Sete (celulares)", "Claro Empresas", 0, "https://contaonline.claro.com.br/webbow/login/initPJ_oqe.do",
        "Login com o código da conta; depois Pagamentos → Boletos para pagamento. O acesso pede uma senha de 6 dígitos e outra de 4."),
    ("Cartão Marlésio — Mastercard Santander", "Santander", 2, "", "A Jane que solicita."),
    ("Fatura cartão Vivo (Jane)", "Vivo", 2, "", "Fatura no nome da Jane — ela mesma solicita."),
    ("Previdência — Marlésio", "Contabilidade", 1, "", "Vem por e-mail da contabilidade. Se não receber, solicitar que eles enviem."),
];

/// Regra 22: uma vez só (marca em configuracoes) e só com a tabela vazia — contando os itens na
/// Lixeira, que ainda existem. Todos ativos e sem busca automática.
pub fn semear_se_necessario(con: &Connection) -> Result<(), String> {
    if config::obter(con, CHAVE_SEMEADO) == "1" {
        return Ok(());
    }
    let n: i64 = con.query_row("SELECT COUNT(*) FROM despesas", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if n == 0 {
        for (i, (nome, fornecedor, forma, url, obs)) in ITENS.iter().enumerate() {
            con.execute(
                "INSERT INTO despesas (nome, fornecedor, forma, metodo_coleta, url_portal, observacoes, ativo, ordem) VALUES (?1, ?2, ?3, 0, ?4, ?5, 1, ?6)",
                params![nome, fornecedor, forma, url, obs, i as i64 + 1],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    config::definir(con, CHAVE_SEMEADO, "1")
}
