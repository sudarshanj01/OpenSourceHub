#include <stdio.h>
#include <stdlib.h>
#include "sip_ffi.h"

int main() {
    printf("--- Testing C ABI (sip-ffi) from C --- \n");
    SipUserAgent* ua = sip_ua_new("127.0.0.1:0");
    if (!ua) {
        printf("Failed to create SipUserAgent!\n");
        return 1;
    }

    printf("SipUserAgent created successfully.\n");
    char* key = sip_ua_make_call(ua, "sip:bob@127.0.0.1:5060", NULL);
    if (key) {
        printf("Placed call transaction key: %s\n", key);
        sip_string_free(key);
    }

    sip_ua_free(ua);
    printf("✅ C ABI test completed successfully!\n");
    return 0;
}
