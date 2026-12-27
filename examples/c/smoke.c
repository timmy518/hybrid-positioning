#include "hybrid_positioning.h"
#include <stdio.h>

/* Layout mismatches fail at compile time, including in a C99 build. */
typedef char config_size_check[(sizeof(hp_config) == HP_CONFIG_SIZE) ? 1 : -1];
typedef char event_size_check[(sizeof(hp_event) == HP_EVENT_SIZE) ? 1 : -1];
typedef char decision_size_check[(sizeof(hp_decision) == HP_DECISION_SIZE) ? 1 : -1];
typedef char v2_config_size_check[(sizeof(hp_v2_config) == HP_V2_CONFIG_SIZE) ? 1 : -1];
typedef char v2_event_size_check[(sizeof(hp_v2_event) == HP_V2_EVENT_SIZE) ? 1 : -1];
typedef char v2_decision_size_check[(sizeof(hp_v2_decision) == HP_V2_DECISION_SIZE) ? 1 : -1];
typedef char v2_xyz_size_check[(sizeof(hp_v2_xyz) == HP_V2_XYZ_SIZE) ? 1 : -1];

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

static hp_v2_event sample_v2(uint32_t kind, uint64_t time_ms)
{
    hp_v2_event event = {0};
    event.kind = kind;
    event.measured_ms = time_ms;
    event.received_ms = time_ms;
    return event;
}

/* Synthetic XYZ sequence from examples/replay/xyz.jsonl. */
static int exercise_xyz(hp_engine *engine)
{
    hp_v2_decision d;
    hp_v2_xyz xyz;
    hp_v2_event event = sample_v2(HP_FIX, 1000);
    event.latitude_deg = 37.0;
    event.longitude_deg = 127.0;
    event.horizontal_error_m = 4.0;
    event.has_msl = 1;
    event.msl_m = 50.0;
    event.has_vertical_error = 1;
    event.vertical_error_m = 1.5;
    CHECK(hp_v2_push(engine, &event, &d) == HP_OK);
    CHECK(d.has_position && d.has_msl && d.msl_m == 50.0);
    CHECK(d.has_source && d.source == HP_SOURCE_VERIFIED);
    CHECK(d.has_vertical_error && d.vertical_error_m == 1.5);

    event = sample_v2(HP_PRESSURE, 1000);
    event.pressure_pa = 100000.0;
    event.has_pressure_error = 1;
    event.pressure_error_pa = 2.0;
    CHECK(hp_v2_push(engine, &event, &d) == HP_OK);
    CHECK(d.has_relative_height && d.relative_height_m == 0.0);

    event = sample_v2(HP_MOTION, 2000);
    event.east_m = 3.0;
    event.north_m = 4.0;
    event.error_m = 0.5;
    CHECK(hp_v2_push(engine, &event, &d) == HP_OK);
    CHECK(d.has_position && !d.synchronized && !d.has_msl);
    CHECK(d.has_vertical_msl && d.vertical_msl_m == 50.0);
    CHECK(hp_v2_get_xyz(&d, &xyz) == HP_OK && !xyz.has_xyz);

    event = sample_v2(HP_PRESSURE, 2000);
    event.pressure_pa = 99964.0;
    event.has_pressure_error = 1;
    event.pressure_error_pa = 2.0;
    CHECK(hp_v2_push(engine, &event, &d) == HP_OK);
    CHECK(d.mode == HP_MODE_INDEPENDENT && d.state == HP_STATE_ESTIMATED);
    CHECK(d.has_local && d.local_east_m == 3.0 && d.local_north_m == 4.0);
    CHECK(d.has_vertical_source && d.vertical_source == HP_SOURCE_BAROMETER);
    CHECK(d.has_vertical_reference_ms && d.local_reference_ms == d.vertical_reference_ms);
    CHECK(d.has_vertical_measured_ms && d.vertical_measured_ms == 2000);
    CHECK(d.synchronized && d.has_position && d.has_msl && d.has_vertical_msl);
    CHECK(d.msl_m == d.vertical_msl_m && d.msl_m > 53.0368 && d.msl_m < 53.0370);
    CHECK(d.has_vertical_up && d.vertical_up_m > 3.0368 && d.vertical_up_m < 3.0370);
    CHECK(d.has_vertical_error && d.vertical_error_m > 1.5);
    CHECK(hp_v2_get_xyz(&d, &xyz) == HP_OK && xyz.has_xyz);
    CHECK(xyz.x_m == 3.0 && xyz.y_m == 4.0 && xyz.z_m == d.vertical_up_m);
    CHECK(xyz.reference_ms == 1000 && xyz.horizontal_ms == 2000 && xyz.vertical_ms == 2000);

    CHECK(hp_v2_travel_event(2200, 2210, 2.0, 90.0, 0.2, 10.0, &event) == HP_OK);
    CHECK(event.kind == HP_MOTION && event.source == HP_SOURCE_INERTIAL);
    CHECK(event.east_m == 2.0 && event.error_m > 0.54 && event.error_m < 0.55);
    CHECK(hp_v2_push(engine, &event, &d) == HP_OK && d.local_east_m == 5.0);
    CHECK(hp_v2_travel_event(0, 0, -1.0, 0.0, 0.0, 0.0, &event) == HP_INVALID_EVENT);
    CHECK(event.kind == 0);
    CHECK(hp_v2_travel_event(0, 0, 1.0, 0.0, 0.0, 0.0, NULL) == HP_NULL);

    event = sample_v2(HP_REVOKE, 1);
    event.source = UINT32_MAX;
    event.has_pressure_error = UINT32_MAX;
    CHECK(hp_v2_push(engine, &event, &d) == HP_OK);
    CHECK(d.state == HP_STATE_DISABLED && d.vertical_state == HP_STATE_DISABLED);
    CHECK(!d.has_position && !d.has_vertical_msl && !d.has_local && !d.synchronized);
    CHECK(d.vertical_msl_m == 0.0 && d.local_north_m == 0.0);
    return 0;
}

int main(void)
{
    hp_engine *engine = NULL;
    hp_v2_config config;
    int result;
    CHECK(hp_abi_version() == HP_ABI_VERSION);
    CHECK(hp_v1_destroy(NULL) == HP_OK);
    CHECK(hp_v1_create(NULL, &engine) == HP_OK && engine != NULL);
    result = exercise(engine);
    CHECK(hp_v1_destroy(engine) == HP_OK);
    if (result != 0) {
        return result;
    }
    engine = NULL;
    CHECK(hp_v2_default_config(&config) == HP_OK);
    CHECK(config.mode == HP_MODE_INDEPENDENT && config.sync_ms == 250);
    CHECK(hp_v2_create(&config, &engine) == HP_OK && engine != NULL);
    result = exercise_xyz(engine);
    CHECK(hp_v2_destroy(engine) == HP_OK);
    if (result == 0) {
        hp_v2_event probe = sample_v2(HP_FIX, 1000);
        hp_v2_decision decision;
        CHECK(hp_v2_create_guarded(NULL, 0.0, 5000, &engine) == HP_INVALID_CONFIG);
        CHECK(engine == NULL);
        CHECK(hp_v2_create_guarded(NULL, 5.0, 5000, &engine) == HP_OK);
        CHECK(hp_v2_push(engine, &probe, &decision) == HP_OK && !decision.has_position);
        CHECK(decision.reason == HP_REASON_AWAITING_FIX);
        probe.measured_ms = probe.received_ms = 2000;
        CHECK(hp_v2_push(engine, &probe, &decision) == HP_OK && decision.has_position);
        CHECK(hp_v2_destroy(engine) == HP_OK);
        puts("C ABI smoke test passed");
    }
    return result;
}
