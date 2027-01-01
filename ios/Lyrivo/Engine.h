// The engine, `crates/mobile/src/ios.rs`. Text is UTF-8 and ends with a zero.
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    // Google's page: the cookie, or NULL when somebody closed it. It may wait. From strdup.
    char *(*sign_in)(void);
    // The session kept by this name, or NULL. From strdup.
    char *(*load)(const char *id);
    bool (*save)(const char *id, const char *session);
    void (*remove)(const char *id);
    void (*log)(const char *line);
    // Whether this internet is paid by what goes through it.
    bool (*metered)(void);
    // Before the microphone opens: whether it may. It may wait for somebody's answer.
    bool (*hear)(void);
    // The microphone is closed again.
    void (*heard)(void);
    // A cover that was asked for, four bytes a pixel, only for as long as the call; NULL when it
    // did not come. `gone`: its turn never came.
    void (*cover)(const char *url, uint32_t side, const uint8_t *pixels, size_t length, bool gone);
} LyrivoHost;

void lyrivo_start(const char *cache, const char *data, const char *config, LyrivoHost host);
// Waits for something new, as JSON; it goes back to lyrivo_free. One thread only.
char *lyrivo_news(void);
// For all text these functions give.
void lyrivo_free(char *text);
void lyrivo_ask(const char *json);
uint64_t lyrivo_position(void);

uint32_t lyrivo_side(uint32_t pixels);
void lyrivo_ask_cover(const char *url, uint32_t side);
// Writes to `to` and gives how many bytes there are; with more than `room` it wrote nothing.
size_t lyrivo_light(const char *theme, const char *accent, int32_t glass, uint8_t *to, size_t room);
char *lyrivo_colors(const char *theme, const char *accent);
char *lyrivo_themes(void);
char *lyrivo_languages(void);
