# Desempenho: versão 1.4 (Go) e versão 2 (Rust)

Medido em 20/12/2026 na mesma máquina (Linux x86_64, 12 núcleos), com o mesmo banco de 5.000 eventos. Telas, abertura e memória: mediana de 5 rodadas alternadas. Conferir, assinar e abrir certificado: 3 rodadas.

| Medida | Go | Rust |
| :-- | --: | --: |
| Conferir um evento no XSD | 5,4 ms | 0,02 ms |
| Assinar um evento | 0,75 ms | 0,44 ms |
| Abrir o certificado | 1,1 ms | 0,6 ms |
| Painel | 55 ms | 1,1 ms |
| Fila | 120 ms, 10.975 KB | 1,1 ms, 58 KB |
| Tela simples (Empresa e Certificado) | 0,56 ms | 0,54 ms |
| Memória ao abrir | 21 MB | 14 MB |
| Memória depois do uso | 97 MB | 15 MB |
| Executável | 17,4 MB | 15,7 MB |
| Abrir o programa | 23 ms | 25 ms |

**O que é da linguagem e o que é do projeto.** Painel e fila ficaram rápidos porque agora têm páginas; a fila antiga mandava os 5.000 eventos de uma vez. O XSD ficou rápido porque a conferência passou para dentro do programa; antes ele abria o `xmllint` a cada evento. Na tela simples, onde os dois fazem o mesmo trabalho, o tempo é igual.

Para repetir a parte de conferir, assinar e abrir o certificado: `cargo test --release --test medir -- --ignored --nocapture`.
