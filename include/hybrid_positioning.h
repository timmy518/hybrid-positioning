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

#ifdef __cplusplus
}
#endif
#endif
