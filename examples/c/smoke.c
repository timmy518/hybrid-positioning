#include "hybrid_positioning.h"
#include <stdio.h>

/* Layout mismatches fail at compile time, including in a C99 build. */
typedef char config_size_check[(sizeof(hp_config) == HP_CONFIG_SIZE) ? 1 : -1];
typedef char event_size_check[(sizeof(hp_event) == HP_EVENT_SIZE) ? 1 : -1];
typedef char decision_size_check[(sizeof(hp_decision) == HP_DECISION_SIZE) ? 1 : -1];

/* All readings and times are synthetic. */
static hp_event sample(uint32_t kind, uint64_t time_ms)
{
    hp_event event = {0};
    event.kind = kind;
    event.measured_ms = time_ms;
    event.received_ms = time_ms;
    return event;
}

static int empty_readings(const hp_decision *d)
{
    return !d->has_position && !d->has_msl && !d->has_relative &&
           !d->has_relative_height && d->measured_ms == 0 &&
           d->fix_ms == 0 && d->relative_ms == 0 &&
           d->relative_height_ms == 0 && d->pressure_reference_ms == 0 &&
           d->latitude_deg == 0.0 && d->longitude_deg == 0.0 &&
           d->horizontal_error_m == 0.0 && d->msl_m == 0.0 &&
           d->east_m == 0.0 && d->north_m == 0.0 && d->error_m == 0.0 &&
           d->relative_height_m == 0.0;
}

/* Keep checks enabled in release builds. */
#define CHECK(expr) do { \
    if (!(expr)) { \
        fprintf(stderr, "Check failed at line %d: %s\n", __LINE__, #expr); \
        return 1; \
    } \
} while (0)

static int exercise(hp_engine *engine)
{
    hp_decision d;
    hp_event event = sample(HP_FIX, 100);
    event.horizontal_error_m = 3.0;
    event.has_msl = 1;
    event.msl_m = 12.0;
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.state == HP_STATE_CONFIRMED && d.reason == HP_REASON_FIX);
    CHECK(d.has_position && d.measured_ms == 100 && d.has_msl && d.msl_m == 12.0);

    event = sample(HP_MOTION, 200);
    event.east_m = 2.0;
    event.north_m = 1.0;
    event.error_m = 0.5;
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.state == HP_STATE_ESTIMATED && d.reason == HP_REASON_MOTION);
    CHECK(d.has_position && d.longitude_deg > 0.0 && d.latitude_deg > 0.0);
    CHECK(d.fix_ms == 100 && d.measured_ms == 200);
    CHECK(!d.has_msl && d.msl_m == 0.0);

    event = sample(HP_PRESSURE, 300);
    event.pressure_pa = 101325.0;
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.has_relative_height && d.relative_height_m == 0.0);
    CHECK(d.relative_height_ms == 300 && d.pressure_reference_ms == 300);

    event = sample(HP_REVOKE, 400);
    /* Even an invalid flag and reversed receipt time cannot block revoke. */
    event.has_msl = UINT32_MAX;
    event.received_ms = 1;
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.state == HP_STATE_DISABLED && d.reason == HP_REASON_REVOKED);
    CHECK(empty_readings(&d));

    event = sample(HP_GRANT, 500);
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.reason == HP_REASON_GRANTED && empty_readings(&d));

    event = sample(HP_MOTION, 600);
    event.east_m = 4.0;
    event.error_m = 1.0;
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.state == HP_STATE_RELATIVE && !d.has_position);
    CHECK(d.has_relative && d.east_m == 4.0 && !d.has_relative_height);
    CHECK(d.relative_ms == 600);

    event = sample(HP_RESET, 700);
    CHECK(hp_v1_push(engine, &event, &d) == HP_OK);
    CHECK(d.reason == HP_REASON_RESET && empty_readings(&d));

    d.latitude_deg = 1.0;
    CHECK(hp_v1_push(engine, NULL, &d) == HP_NULL);
    CHECK(empty_readings(&d));
    return 0;
}

int main(void)
{
    hp_engine *engine = NULL;
    int result;
    CHECK(hp_abi_version() == HP_ABI_VERSION);
    CHECK(hp_v1_destroy(NULL) == HP_OK);
    CHECK(hp_v1_create(NULL, &engine) == HP_OK && engine != NULL);
    result = exercise(engine);
    CHECK(hp_v1_destroy(engine) == HP_OK);
    if (result == 0) {
        puts("C ABI smoke test passed");
    }
    return result;
}
