// Comportamento das telas. Nada de script dentro do HTML: a política de segurança da página não deixa.
(function () {
  'use strict';
  var senha = ''; // só na memória desta aba, para não digitar a cada passo

  function aviso(texto) {
    var c = document.getElementById('conteudo');
    if (!c) return;
    var d = document.createElement('div');
    d.className = 'flash flash-err';
    d.setAttribute('role', 'alert');
    d.textContent = texto;
    c.prepend(d);
    d.scrollIntoView({ block: 'center' });
  }

  function incluir(b) {
    var grupo = b.closest('[data-grupo]');
    var ev = b.closest('[data-evento]').dataset.evento;
    b.disabled = true;
    fetch('/eventos/' + ev + '/parte?caminho=' + encodeURIComponent(b.dataset.incluir))
      .then(function (r) { if (!r.ok) throw new Error(); return r.text(); })
      .then(function (t) {
        var lista = grupo.querySelector('[data-itens]');
        lista.insertAdjacentHTML('beforeend', t);
        grupo.classList.remove('fechado');
        if (!('repete' in b.dataset)) b.hidden = true;
        var novo = lista.lastElementChild.querySelector('input:not([type=hidden]), select');
        if (novo) novo.focus();
      })
      .catch(function () { aviso('Não consegui abrir este grupo. Recarregue a página.'); })
      .finally(function () { b.disabled = false; });
  }

  function tirar(b) {
    var grupo = b.closest('[data-grupo]');
    b.closest('[data-parte]').remove();
    var mais = grupo.querySelector(':scope > [data-incluir]');
    if (mais) { mais.hidden = false; mais.focus(); }
  }

  document.addEventListener('click', function (e) {
    var b = e.target.closest('button, a, [data-modal]');
    if (!b) return;
    if ('incluir' in b.dataset) incluir(b);
    else if ('tirar' in b.dataset) tirar(b);
    else if ('fechar' in b.dataset || e.target === b && 'modal' in b.dataset) document.getElementById('modal').replaceChildren();
    else if ('copiar' in b.dataset) {
      navigator.clipboard.writeText(b.closest('[data-modal]').querySelector('textarea').value);
      b.textContent = 'Copiado';
    } else if ('campo' in b.dataset) {
      var alvo = document.getElementById(b.dataset.campo);
      if (alvo) { e.preventDefault(); e.stopPropagation(); alvo.focus(); alvo.scrollIntoView({ block: 'center' }); }
    }
  }, true);

  // Sugestões: tabelas oficiais e colaboradores.
  var espera, pedido = 0;
  function fechar() { document.querySelectorAll('.lista-sugestoes').forEach(function (x) { x.remove(); }); }

  function escolher(campo, v, pessoa) {
    campo.value = v;
    if (pessoa) {
      var base = campo.name.slice(0, campo.name.lastIndexOf('/') + 1);
      [['matricula', pessoa.matricula], ['nmTrab', pessoa.nome]].forEach(function (p) {
        var c = document.getElementById(base + p[0]);
        if (c && !c.value) c.value = p[1];
      });
    }
    fechar();
    campo.focus();
  }

  function sugerir(campo) {
    var n = ++pedido;
    fetch(campo.dataset.busca + '?q=' + encodeURIComponent(campo.value)).then(function (r) { return r.json(); }).then(function (l) {
      if (n !== pedido || document.activeElement !== campo) return;
      fechar();
      if (!l.length) return;
      var d = document.createElement('div');
      d.className = 'lista-sugestoes';
      l.forEach(function (x) {
        var pessoa = !Array.isArray(x);
        var b = document.createElement('button');
        b.type = 'button';
        b.className = 'sugestao';
        b.textContent = pessoa ? x.nome + ' (' + x.cpf + ')' : x[0] + ' - ' + x[1];
        b.addEventListener('click', function () { escolher(campo, pessoa ? x.cpf : x[0], pessoa && x); });
        d.appendChild(b);
      });
      campo.insertAdjacentElement('afterend', d);
    }).catch(fechar);
  }

  document.addEventListener('input', function (e) {
    if (e.target.matches('[data-senha]')) senha = e.target.value;
    if (!e.target.matches('[data-busca]')) return;
    clearTimeout(espera);
    if (e.target.value.trim().length < 2) return fechar();
    espera = setTimeout(sugerir, 200, e.target);
  });

  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') { fechar(); var m = document.getElementById('modal'); if (m) m.replaceChildren(); }
    var lista = document.querySelector('.lista-sugestoes');
    if (!lista || e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    var b = Array.from(lista.children), i = b.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : -1);
    if (b[i]) { e.preventDefault(); b[i].focus(); }
  });
  document.addEventListener('focusin', function (e) {
    if (!e.target.closest('.lista-sugestoes') && !e.target.matches('[data-busca]')) fechar();
  });

  function pronto() {
    document.querySelectorAll('[data-senha]').forEach(function (c) { if (!c.value) c.value = senha; });
    var f = document.querySelector('#conteudo .flash');
    if (f) f.scrollIntoView({ block: 'nearest' });
  }
  document.addEventListener('htmx:afterSettle', pronto);
  document.addEventListener('htmx:responseError', function (e) { aviso(e.detail.xhr.responseText || 'O programa não concluiu o pedido.'); });
  document.addEventListener('htmx:sendError', function () { aviso('O programa está fechado. Abra de novo e recarregue a página.'); });
  // Enquanto a resposta não vem, o botão não aceita outro clique.
  document.addEventListener('htmx:beforeRequest', function (e) { var b = e.detail.elt.closest('form, button'); if (b) b.setAttribute('aria-busy', 'true'); });
  document.addEventListener('htmx:afterRequest', function (e) { var b = e.detail.elt.closest('form, button'); if (b) b.removeAttribute('aria-busy'); });
})();
