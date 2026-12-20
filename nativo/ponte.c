#include <string.h>
#include <libxml/parser.h>
#include <libxml/parserInternals.h>
#include <libxml/tree.h>
#include <libxml/c14n.h>
#include <libxml/xmlschemas.h>

typedef struct { const char *nome; const char *dados; size_t tam; } VeArquivo;
typedef struct { const VeArquivo *lista; size_t n; } VeArquivos;
typedef void (*VeAviso)(void *ud, int linha, const char *msg);
typedef struct { VeAviso cb; void *ud; } VeSaida;

static void ao_errar(void *p, const xmlError *e) {
    VeSaida *s = p;
    if (e && e->message) s->cb(s->ud, e->line, e->message);
}

/* Só entrega os XSD embutidos: nenhum arquivo do disco e nenhum endereço é aberto. */
static xmlParserErrors abrir(void *ctxt, const char *url, const char *id, xmlResourceType tipo,
                             xmlParserInputFlags flags, xmlParserInput **out) {
    const VeArquivos *a = ctxt;
    const char *base = strrchr(url, '/');
    size_t i;
    (void)id; (void)tipo; (void)flags;
    base = base ? base + 1 : url;
    for (i = 0; i < a->n; i++)
        if (strcmp(a->lista[i].nome, base) == 0) {
            *out = xmlNewInputFromMemory(url, a->lista[i].dados, a->lista[i].tam, XML_INPUT_BUF_STATIC);
            return *out ? XML_ERR_OK : XML_ERR_NO_MEMORY;
        }
    return XML_IO_ENOENT;
}

static xmlDocPtr ler(const char *xml, int tam, VeSaida *s) {
    xmlParserCtxtPtr c = xmlNewParserCtxt();
    xmlDocPtr d;
    if (!c) return NULL;
    xmlCtxtSetErrorHandler(c, ao_errar, s);
    d = xmlCtxtReadMemory(c, xml, tam, "evento.xml", NULL, XML_PARSE_NONET | XML_PARSE_NO_XXE);
    xmlFreeParserCtxt(c);
    if (d && d->intSubset) { /* eSocial não usa DTD; entidades próprias só servem para ataque */
        s->cb(s->ud, 1, "o XML traz DOCTYPE, que o eSocial não aceita");
        xmlFreeDoc(d);
        return NULL;
    }
    return d;
}

void ve_iniciar(void) { xmlInitParser(); }

xmlSchemaPtr ve_esquema(const char *principal, const VeArquivo *lista, size_t n, VeAviso cb, void *ud) {
    VeArquivos a = { lista, n };
    VeSaida s = { cb, ud };
    xmlSchemaPtr e;
    xmlSchemaParserCtxtPtr c = xmlSchemaNewParserCtxt(principal);
    if (!c) return NULL;
    xmlSchemaSetParserStructuredErrors(c, ao_errar, &s);
    xmlSchemaSetResourceLoader(c, abrir, &a);
    e = xmlSchemaParse(c);
    xmlSchemaFreeParserCtxt(c);
    return e;
}

/* 0 = válido; 1 = reprovado; -1 = não deu para ler */
int ve_validar(xmlSchemaPtr e, const char *xml, int tam, VeAviso cb, void *ud) {
    VeSaida s = { cb, ud };
    int r = -1;
    xmlSchemaValidCtxtPtr v;
    xmlDocPtr d = ler(xml, tam, &s);
    if (!d) return -1;
    v = xmlSchemaNewValidCtxt(e);
    if (v) {
        xmlSchemaSetValidStructuredErrors(v, ao_errar, &s);
        r = xmlSchemaValidateDoc(v, d);
        if (r > 0) r = 1;
        xmlSchemaFreeValidCtxt(v);
    }
    xmlFreeDoc(d);
    return r;
}

/* C14N 1.0 inclusiva, sem comentários. Com `assinado`, o elemento <Signature> raiz é retirado antes
   (transformação enveloped-signature). */
int ve_c14n(const char *xml, int tam, int assinado, unsigned char **out, VeAviso cb, void *ud) {
    VeSaida s = { cb, ud };
    int r;
    xmlDocPtr d = ler(xml, tam, &s);
    if (!d) return -1;
    if (assinado) {
        xmlNodePtr n = xmlDocGetRootElement(d)->children, prox;
        for (; n; n = prox) {
            prox = n->next;
            if (n->type == XML_ELEMENT_NODE && strcmp((const char *)n->name, "Signature") == 0) {
                xmlUnlinkNode(n);
                xmlFreeNode(n);
            }
        }
    }
    r = xmlC14NDocDumpMemory(d, NULL, XML_C14N_1_0, NULL, 0, (xmlChar **)out);
    xmlFreeDoc(d);
    return r;
}

void ve_livre(unsigned char *p) { xmlFree(p); }
