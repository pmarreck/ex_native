#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    PCRE2_UCHAR version[64];
    if (argc != 2 || pcre2_config(PCRE2_CONFIG_VERSION, version) < 0)
        return 1;
    if (strcspn((char *)version, " ") != strlen(argv[1]) ||
        memcmp(version, argv[1], strlen(argv[1])) != 0) {
        fprintf(stderr, "Expected PCRE2 %s, got %s\n", argv[1], version);
        return 1;
    }

    // The prefix through the NUL is valid. The full pattern has an open group.
    const PCRE2_UCHAR pattern[] = {'a', 0, '('};
    int error;
    PCRE2_SIZE offset;
    pcre2_code *code = pcre2_compile(pattern, sizeof(pattern) - 1, 0, &error, &offset, NULL);
    if (!code) {
        fprintf(stderr, "Valid pattern failed with error %d at %zu\n", error, offset);
        return 1;
    }
    // Check both the fork's header and the implementation in the linked archive.
    int compatibility;
    int rc = pcre2_pattern_info(code, PCRE2_INFO_DFA_COMPATIBILITY, &compatibility);
    pcre2_code_free(code);
    if (rc != 0 || compatibility != 0) {
        fputs("Expected the PCRE2 fork's DFA query to accept a literal\n", stderr);
        return 1;
    }
    code = pcre2_compile(pattern, sizeof(pattern), 0, &error, &offset, NULL);
    if (code || error != PCRE2_ERROR_MISSING_CLOSING_PARENTHESIS || offset != sizeof(pattern)) {
        pcre2_code_free(code);
        fputs("Expected an unclosed group after the embedded NUL\n", stderr);
        return 1;
    }
    return 0;
}
