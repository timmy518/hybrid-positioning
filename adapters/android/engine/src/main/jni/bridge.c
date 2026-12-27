// SPDX-License-Identifier: Apache-2.0
#include <jni.h>
#include <math.h>
#include "hybrid_positioning.h"

_Static_assert(sizeof(hp_v2_config) == HP_V2_CONFIG_SIZE, "config layout");
_Static_assert(sizeof(hp_v2_event) == HP_V2_EVENT_SIZE, "event layout");
_Static_assert(sizeof(hp_v2_decision) == HP_V2_DECISION_SIZE, "decision layout");
_Static_assert(sizeof(hp_v2_xyz) == HP_V2_XYZ_SIZE, "xyz layout");

JNIEXPORT jlong JNICALL
Java_io_github_timmy518_hybridpositioning_Engine_create(JNIEnv *env, jobject self, jboolean comparison) {
    (void)env;
    (void)self;
    hp_v2_config config;
    hp_engine *engine = NULL;
    if (hp_abi_version() != HP_ABI_VERSION || hp_v2_default_config(&config) != HP_OK)
        return 0;
    config.mode = comparison ? HP_MODE_DEVICE_GNSS : HP_MODE_INDEPENDENT;
    if (hp_v2_create(&config, &engine) != HP_OK)
        return 0;
    return (jlong)(intptr_t)engine;
}

JNIEXPORT jboolean JNICALL
Java_io_github_timmy518_hybridpositioning_Engine_destroy(JNIEnv *env, jobject self, jlong handle) {
    (void)env;
    (void)self;
    return hp_v2_destroy((hp_engine *)(intptr_t)handle) == HP_OK;
}

JNIEXPORT jdoubleArray JNICALL
Java_io_github_timmy518_hybridpositioning_Engine_step(
    JNIEnv *env, jobject self, jlong handle, jint kind, jlong measured, jlong received,
    jboolean gps, jdouble latitude, jdouble longitude, jdouble error, jdouble msl,
    jdouble vertical_error, jdouble pressure, jdouble pressure_error, jdouble east, jdouble north,
    jdouble distance, jdouble heading, jdouble distance_error, jdouble heading_error) {
    (void)self;
    if (measured < 0 || received < 0)
        return NULL;

    hp_v2_event event = {0};
    event.kind = (uint32_t)kind;
    event.measured_ms = (uint64_t)measured;
    event.received_ms = (uint64_t)received;
    switch (event.kind) {
    case HP_FIX:
        event.source = gps ? HP_SOURCE_DEVICE_GNSS : HP_SOURCE_VERIFIED;
        event.latitude_deg = latitude;
        event.longitude_deg = longitude;
        event.horizontal_error_m = error;
        if (!isnan(msl)) {
            event.has_msl = 1;
            event.msl_m = msl;
        }
        if (!isnan(vertical_error)) {
            event.has_vertical_error = 1;
            event.vertical_error_m = vertical_error;
        }
        break;
    case HP_PRESSURE:
        event.source = HP_SOURCE_BAROMETER;
        event.pressure_pa = pressure;
        if (!isnan(pressure_error)) {
            event.has_pressure_error = 1;
            event.pressure_error_pa = pressure_error;
        }
        break;
    case HP_MOTION:
        if (!isnan(distance)) {
            if (hp_v2_travel_event((uint64_t)measured, (uint64_t)received, distance,
                                   heading, distance_error, heading_error, &event) != HP_OK)
                return NULL;
            break;
        }
        event.source = HP_SOURCE_INERTIAL;
        event.east_m = east;
        event.north_m = north;
        event.error_m = error;
        break;
    case HP_TICK:
    case HP_RESET:
    case HP_REVOKE:
        break;
    default:
        return NULL;
    }

    hp_v2_decision d;
    if (hp_v2_push((hp_engine *)(intptr_t)handle, &event, &d) != HP_OK)
        return NULL;
    hp_v2_xyz xyz;
    if (hp_v2_get_xyz(&d, &xyz) != HP_OK)
        return NULL;

    // Private wire format shared with Snapshot.kt. NaN is missing, zero is valid.
    // Integer milliseconds from Android's signed nanosecond clock fit exactly.
    const jdouble fields[] = {
        d.state, d.reason, d.has_source ? (double)d.source : NAN,
        d.has_position ? d.latitude_deg : NAN,
        d.has_position ? d.longitude_deg : NAN,
        d.has_position ? d.horizontal_error_m : NAN,
        d.has_position ? (double)d.measured_ms : NAN,
        d.has_local ? d.local_east_m : NAN,
        d.has_local ? d.local_north_m : NAN,
        d.has_local ? d.local_error_m : NAN,
        d.has_local ? (double)d.local_measured_ms : NAN,
        d.vertical_state, d.vertical_reason,
        d.has_vertical_source ? (double)d.vertical_source : NAN,
        d.has_vertical_msl ? d.vertical_msl_m : NAN,
        d.has_vertical_up ? d.vertical_up_m : NAN,
        d.has_vertical_error ? d.vertical_error_m : NAN,
        d.has_vertical_measured_ms ? (double)d.vertical_measured_ms : NAN,
        d.synchronized,
        d.has_local ? (double)d.local_reference_ms : NAN,
        d.has_vertical_reference_ms ? (double)d.vertical_reference_ms : NAN,
        xyz.has_xyz ? xyz.x_m : NAN,
        xyz.has_xyz ? xyz.y_m : NAN,
        xyz.has_xyz ? xyz.z_m : NAN,
    };
    const jsize count = (jsize)(sizeof(fields) / sizeof(fields[0]));
    jdoubleArray result = (*env)->NewDoubleArray(env, count);
    if (result)
        (*env)->SetDoubleArrayRegion(env, result, 0, count, fields);
    return result;
}
