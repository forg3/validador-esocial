/* Configuração mínima: XML, C14N e XSD. Vale para Linux, macOS e Windows. */
#define HAVE_STDINT_H 1
#define XML_SYSCONFDIR "/etc"
#define HAVE_DECL_GLOB 0
#define HAVE_DECL_MMAP 0
#if defined(__APPLE__) || defined(__linux__)
#define HAVE_DECL_GETENTROPY 1
#else
#define HAVE_DECL_GETENTROPY 0
#endif
#if defined(_MSC_VER)
#define XML_THREAD_LOCAL __declspec(thread)
#else
#define XML_THREAD_LOCAL _Thread_local
#endif
