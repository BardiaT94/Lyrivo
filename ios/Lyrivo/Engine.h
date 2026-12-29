// The engine, `crates/mobile/src/ios.rs`. Text is UTF-8 and ends with a zero.
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    // Google's page: the cookie, or NULL when somebody closed it. It may wait. From strdup.
    char *(*sign_in)(void);
    // The session kept by this name, or NULL. From strdup.
    char *(*load)(const char *id);
    bool (*save)(const char *id, const char *session);
    void (*remove)(const char *id);
    void (*log)(const char *line);
} LyrivoHost;

void lyrivo_start(const char *cache, const char *data, const char *config, LyrivoHost host);
// Waits for something new, as JSON; it goes back to lyrivo_free. One thread only.
char *lyrivo_news(void);
void lyrivo_free(char *news);
void lyrivo_ask(const char *json);
uint64_t lyrivo_position(void);
