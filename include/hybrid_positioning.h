/* Copyright 2026 timmy518
 * SPDX-License-Identifier: Apache-2.0 */

#ifndef HYBRID_POSITIONING_H
#define HYBRID_POSITIONING_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#ifdef _WIN32
#define HP_CALL __cdecl
#else
#define HP_CALL
#endif

#define HP_ABI_VERSION UINT32_C(1)
#define HP_CONFIG_SIZE UINT32_C(24)
#define HP_EVENT_SIZE UINT32_C(88)
#define HP_DECISION_SIZE UINT32_C(128)

/* Call status is independent of the engine's decision. */
#define HP_OK             UINT32_C(0)
#define HP_NULL           UINT32_C(1)
#define HP_INVALID_CONFIG UINT32_C(2)
#define HP_INVALID_EVENT  UINT32_C(3)
#define HP_INTERNAL       UINT32_C(4)

#define HP_FIX      UINT32_C(1)
#define HP_MOTION   UINT32_C(2)
#define HP_PRESSURE UINT32_C(3)
#define HP_TICK     UINT32_C(4)
#define HP_RESET    UINT32_C(5)
#define HP_REVOKE   UINT32_C(6)
#define HP_GRANT    UINT32_C(7)
#define HP_CONFLICT UINT32_C(8)

#define HP_STATE_UNKNOWN   UINT32_C(0)
#define HP_STATE_CONFIRMED UINT32_C(1)
#define HP_STATE_ESTIMATED UINT32_C(2)
#define HP_STATE_RELATIVE  UINT32_C(3)
#define HP_STATE_HELD      UINT32_C(4)
#define HP_STATE_DISABLED  UINT32_C(5)

#define HP_REASON_NO_ANCHOR    UINT32_C(0)
#define HP_REASON_FIX          UINT32_C(1)
#define HP_REASON_MOTION       UINT32_C(2)
#define HP_REASON_PRESSURE     UINT32_C(3)
#define HP_REASON_TICK         UINT32_C(4)
#define HP_REASON_RESET        UINT32_C(5)
#define HP_REASON_REVOKED      UINT32_C(6)
#define HP_REASON_GRANTED      UINT32_C(7)
#define HP_REASON_CONFLICT     UINT32_C(8)
#define HP_REASON_STALE        UINT32_C(9)
#define HP_REASON_OUT_OF_ORDER UINT32_C(10)
#define HP_REASON_INVALID      UINT32_C(11)
#define HP_REASON_GAP_EXCEEDED UINT32_C(12)
#define HP_REASON_ERROR_EXCEEDED UINT32_C(13)
#define HP_REASON_DISABLED     UINT32_C(14)
#define HP_REASON_FUTURE       UINT32_C(15)
#define HP_REASON_DUPLICATE    UINT32_C(16)
#define HP_REASON_BEFORE_RESET UINT32_C(17)

typedef struct hp_engine hp_engine;

typedef struct hp_config {
    uint64_t max_age_ms;
    uint64_t max_gap_ms;
    double max_error_m;
} hp_config;

/* Zero-initialize, then set kind, both times and the relevant sample fields.
 * HP_REVOKE clears state even with malformed times or has_msl. */
typedef struct hp_event {
    uint32_t kind;
    uint32_t has_msl; /* 1 only for a fix with mean sea level altitude */
    uint64_t measured_ms;
    uint64_t received_ms;
    double latitude_deg;
    double longitude_deg;
    double horizontal_error_m;
    double msl_m;
    double east_m;
    double north_m;
    double error_m;
    double pressure_pa;
} hp_event;

/* Read each group only when its has_* flag is 1. Absent fields are zero. */
typedef struct hp_decision {
    uint32_t state;
    uint32_t reason;
    uint32_t has_position;
    uint32_t has_msl;
    uint32_t has_relative;
    uint32_t has_relative_height;
    uint64_t measured_ms; /* position timestamp */
    uint64_t fix_ms; /* verified anchor for this position */
    uint64_t relative_ms;
    uint64_t relative_height_ms;
    uint64_t pressure_reference_ms;
    double latitude_deg;
    double longitude_deg;
    double horizontal_error_m;
    double msl_m;
    double east_m;
    double north_m;
    double error_m;
    double relative_height_m;
} hp_decision;

uint32_t HP_CALL hp_abi_version(void);

/* Non-null arguments must be valid, aligned and disjoint for the call.
 * NULL config selects defaults. On failure *out is NULL when out is valid. */
uint32_t HP_CALL hp_v1_create(const hp_config *config, hp_engine **out);

/* Use one live engine exclusively for each call. Inputs are copied.
 * A non-OK status clears *out when out is valid. Destroy on HP_INTERNAL. */
uint32_t HP_CALL hp_v1_push(hp_engine *engine, const hp_event *event, hp_decision *out);

/* Consumes a live engine exactly once. NULL is a successful no-op. */
uint32_t HP_CALL hp_v1_destroy(hp_engine *engine);

/* Additive v2 interface. hp_abi_version() continues to report the base ABI.
 * Use matching create/push/destroy versions for the lifetime of a handle. */
#define HP_V2_CONFIG_SIZE   UINT32_C(64)
#define HP_V2_EVENT_SIZE    UINT32_C(128)
#define HP_V2_DECISION_SIZE UINT32_C(272)
#define HP_V2_XYZ_SIZE      UINT32_C(56)

#define HP_ALTITUDE          UINT32_C(9)
#define HP_CLIMB             UINT32_C(10)
#define HP_VERTICAL_CONFLICT UINT32_C(11)
#define HP_CANDIDATE         UINT32_C(12)

#define HP_STATE_CANDIDATE          UINT32_C(6)
#define HP_REASON_ALTITUDE          UINT32_C(18)
#define HP_REASON_CLIMB             UINT32_C(19)
#define HP_REASON_SOURCE_EXCLUDED   UINT32_C(20)
#define HP_REASON_CANDIDATE         UINT32_C(21)
#define HP_REASON_VERTICAL_CONFLICT UINT32_C(22)
#define HP_REASON_AWAITING_FIX      UINT32_C(23)

#define HP_MODE_INDEPENDENT UINT32_C(0)
#define HP_MODE_DEVICE_GNSS UINT32_C(1)
#define HP_MODE_SYSTEM      UINT32_C(2)

#define HP_SOURCE_VERIFIED    UINT32_C(0)
#define HP_SOURCE_SATELLITE   UINT32_C(1)
#define HP_SOURCE_RADIO       UINT32_C(2)
#define HP_SOURCE_DEVICE_GNSS UINT32_C(3)
#define HP_SOURCE_SYSTEM      UINT32_C(4)
#define HP_SOURCE_INERTIAL    UINT32_C(5)
#define HP_SOURCE_BAROMETER   UINT32_C(6)

/* Initialize with hp_v2_default_config before overriding individual limits. */
typedef struct hp_v2_config {
    uint64_t max_age_ms;
    uint64_t max_gap_ms;
    double max_error_m;
    uint64_t max_vertical_age_ms;
    uint64_t max_vertical_gap_ms;
    double max_vertical_error_m;
    uint64_t sync_ms;
    uint32_t mode;
    uint32_t reserved; /* must be zero */
} hp_v2_config;

/* Zero-initialize each event. Set kind and both times. Source defaults to
 * HP_SOURCE_VERIFIED. HP_REVOKE ignores all payload and metadata fields. */
typedef struct hp_v2_event {
    uint32_t kind;
    uint32_t has_msl; /* optional for HP_FIX, required (1) for HP_ALTITUDE */
    uint64_t measured_ms;
    uint64_t received_ms;
    double latitude_deg;
    double longitude_deg;
    double horizontal_error_m;
    double msl_m;
    double east_m;
    double north_m;
    double error_m; /* HP_MOTION or HP_CLIMB */
    double pressure_pa;
    uint32_t source;
    uint32_t has_vertical_error; /* optional when has_msl is 1 */
    uint32_t has_pressure_error; /* optional for HP_PRESSURE */
    uint32_t area_id; /* HP_CANDIDATE */
    double vertical_error_m;
    double pressure_error_pa;
    double up_m; /* HP_CLIMB */
} hp_v2_event;

/* All flags are 0 or 1. Absent fields are zero. The position's msl_m
 * requires synchronization. Check vertical_* independently of position. */
typedef struct hp_v2_decision {
    uint32_t state;
    uint32_t reason;
    uint32_t has_position;
    uint32_t has_msl;
    uint32_t has_relative;
    uint32_t has_relative_height;
    uint64_t measured_ms;
    uint64_t fix_ms;
    uint64_t relative_ms;
    uint64_t relative_height_ms;
    uint64_t pressure_reference_ms;
    double latitude_deg;
    double longitude_deg;
    double horizontal_error_m;
    double msl_m;
    double east_m;
    double north_m;
    double error_m;
    double relative_height_m;
    uint32_t mode;
    uint32_t has_source;
    uint32_t source; /* latest accepted horizontal source */
    uint32_t has_local;
    uint32_t has_area_id;
    uint32_t area_id;
    uint32_t synchronized;
    uint32_t vertical_state;
    uint32_t vertical_reason;
    uint32_t has_vertical_msl;
    uint32_t has_vertical_up;
    uint32_t has_vertical_error;
    uint32_t has_vertical_measured_ms;
    uint32_t has_vertical_reference_ms;
    uint32_t has_vertical_source;
    uint32_t vertical_source;
    uint64_t local_measured_ms;
    uint64_t local_reference_ms;
    double local_east_m;
    double local_north_m;
    double local_error_m;
    uint64_t vertical_measured_ms;
    uint64_t vertical_reference_ms;
    double vertical_msl_m;
    double vertical_up_m;
    double vertical_error_m;
} hp_v2_decision;

/* Optional east/north/up tuple derived from a successful v2 decision. */
typedef struct hp_v2_xyz {
    uint32_t has_xyz;
    uint32_t reserved;
    double x_m;
    double y_m;
    double z_m;
    uint64_t reference_ms;
    uint64_t horizontal_ms;
    uint64_t vertical_ms;
} hp_v2_xyz;

/* Same ownership, null and failure rules as v1. NULL config uses defaults.
 * hp_v2_default_config requires a writable, non-null output. */
uint32_t HP_CALL hp_v2_default_config(hp_v2_config *out);
/* Convert a straight segment into an HP_MOTION event. Heading is clockwise
 * from true north in [0,360) degrees, heading error in [0,180] degrees.
 * HP_INVALID_EVENT means bad travel data. hp_v2_push checks the clocks. */
uint32_t HP_CALL hp_v2_travel_event(uint64_t measured_ms, uint64_t received_ms,
    double distance_m, double heading_deg, double distance_error_m,
    double heading_error_deg, hp_v2_event *out);
uint32_t HP_CALL hp_v2_create(const hp_v2_config *config, hp_engine **out);
/* Optional same-source continuity check. Requires two consistent fixes after
 * startup, source changes, gaps and conflicts. The speed and interval must
 * be positive. The config follows the same rules as hp_v2_create. */
uint32_t HP_CALL hp_v2_create_guarded(const hp_v2_config *config,
    double max_speed_mps, uint64_t max_interval_ms, hp_engine **out);
uint32_t HP_CALL hp_v2_push(hp_engine *engine, const hp_v2_event *event, hp_v2_decision *out);
/* Both pointers required. HP_OK with has_xyz == 0 if components are missing,
 * out of sync or have different reference times. Does not access the engine. */
uint32_t HP_CALL hp_v2_get_xyz(const hp_v2_decision *decision, hp_v2_xyz *out);
uint32_t HP_CALL hp_v2_destroy(hp_engine *engine);

#ifdef __cplusplus
}
#endif
#endif
