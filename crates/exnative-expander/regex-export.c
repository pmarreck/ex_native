/* Only /E exposes the serialized bytecode of the runtime PCRE2. Link
 * this translation unit with that archive and hide its PCRE2 symbols
 * before it meets the frontend validator. No context, code pointer or
 * allocation can cross from one PCRE2 version to the other. */
#define PCRE2_CODE_UNIT_WIDTH 8
#include <stddef.h>
#include <stdint.h>
#include <pcre2.h>

uint8_t *exnative_regex_export(const uint8_t *source, size_t length,
                               uint32_t flags, int any_crlf, size_t *size) {
    pcre2_compile_context *context = pcre2_compile_context_create(NULL);
    if (context == NULL) return NULL;
    if (any_crlf && pcre2_set_newline(context, PCRE2_NEWLINE_ANYCRLF) != 0) {
        pcre2_compile_context_free(context);
        return NULL;
    }
    int error;
    PCRE2_SIZE offset;
    pcre2_code *compiled = pcre2_compile(source, length, flags, &error, &offset, context);
    pcre2_compile_context_free(context);
    if (compiled == NULL) return NULL;

    const pcre2_code *patterns[] = {compiled};
    uint8_t *bytes = NULL;
    int count = pcre2_serialize_encode(patterns, 1, &bytes, size, NULL);
    pcre2_code_free(compiled);
    return count == 1 ? bytes : NULL;
}

void exnative_regex_export_free(uint8_t *bytes) {
    pcre2_serialize_free(bytes);
}
