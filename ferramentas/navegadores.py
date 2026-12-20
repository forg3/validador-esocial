"""As telas em cada navegador. Uso: navegadores.py <executável> chromium|firefox|webkit|chrome|msedge ..."""
import subprocess
import sys
import tempfile
import time
import urllib.request

from playwright.sync_api import sync_playwright

URL = "http://localhost:8770"


def roteiro(p, erros):
    p.goto(URL + "/login")
    p.fill("#senha", "errada")
    p.click("main button")
    p.wait_for_selector(".flash-err")
    erros.clear()  # o 401 da senha errada aparece no console, como deve
    p.fill("#senha", "teste")
    p.click("main button")
    p.wait_for_selector("#conteudo")

    p.goto(URL + "/configuracao")
    p.fill("#razao_social", "Construção & Cia")
    p.fill("#cnpj", "11.222.333/0001-81")
    p.click("text=Gravar empresa")
    p.wait_for_selector(".flash-ok")

    # Incluir e retirar grupo, recusa que preserva o digitado, e gravar.
    p.goto(URL + "/eventos/S-2220")
    n = p.locator("[data-parte]").count()
    p.locator("button[data-incluir]:visible").first.click()
    p.wait_for_function("n => document.querySelectorAll('[data-parte]').length > n", arg=n)
    p.locator("button[data-tirar]:visible").first.click()
    p.goto(URL + "/eventos/S-1298")
    p.select_option("[id='ideEvento/indApuracao']", "1")
    p.fill("[id='ideEvento/perApur']", "outubro")
    p.click("text=Conferir e gravar na fila")
    p.wait_for_selector("#erros")
    assert p.input_value("[id='ideEvento/perApur']") == "outubro", "perdeu o que foi digitado"
    p.fill("[id='ideEvento/perApur']", "2026-10")
    p.click("text=Conferir e gravar na fila")
    p.wait_for_selector(".flash-ok")

    p.goto(URL + "/fila")
    linhas = p.locator("[id^=linha-evento-]").count()
    assert linhas == 1, f"{linhas} eventos na fila"
    erro = [e for e in erros if e]
    assert not erro, erro

    for tela in ["/", "/eventos", "/fila", "/colaboradores", "/configuracao", "/relatorios", "/canteiro", "/eventos/S-2220"]:
        for largura in (1280, 390):
            p.set_viewport_size({"width": largura, "height": 800})
            p.goto(URL + tela)
            sobra = p.evaluate("document.documentElement.scrollWidth - innerWidth")
            assert sobra <= 0, f"{tela} passa {sobra}px da janela de {largura}"
    assert not erros, erros


falhas = 0
with sync_playwright() as pw:
    for nome in sys.argv[2:]:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as dados:
            app = subprocess.Popen([sys.argv[1], "-sem-navegador", "-porta", "8770", "-senha", "teste", "-dados", dados], stdout=subprocess.DEVNULL)
            try:
                for _ in range(60):
                    try:
                        urllib.request.urlopen(URL + "/login")
                        break
                    except OSError:
                        time.sleep(0.2)
                canal = nome in ("chrome", "msedge")
                nav = (pw.chromium if canal else getattr(pw, nome)).launch(**({"channel": nome} if canal else {}))
                p = nav.new_page()
                p.set_default_timeout(15000)
                erros = []
                p.on("console", lambda m: erros.append(m.text) if m.type == "error" else None)
                p.on("pageerror", lambda e: erros.append(str(e)))
                try:
                    roteiro(p, erros)
                    print(f"{nome} {nav.version}: passou", flush=True)
                except Exception as e:
                    falhas += 1
                    print(f"{nome} {nav.version}: FALHOU em {p.url}: {e}\n{erros}", flush=True)
                nav.close()
            finally:
                app.kill()
                app.wait()
sys.exit(falhas > 0)
