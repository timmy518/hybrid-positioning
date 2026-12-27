#pragma once
#include "../../include/hybrid_positioning.h"

// Expose UINT32_C expressions as typed constants even when the Swift
// importer cannot represent the original macros.
static const uint32_t hpBaseVersion = HP_ABI_VERSION;
static const uint32_t hpConfigBytes = HP_V2_CONFIG_SIZE;
static const uint32_t hpEventBytes = HP_V2_EVENT_SIZE;
static const uint32_t hpDecisionBytes = HP_V2_DECISION_SIZE;
static const uint32_t hpXyzBytes = HP_V2_XYZ_SIZE;
static const uint32_t hpOK = HP_OK;
static const uint32_t hpInternal = HP_INTERNAL;
static const uint32_t hpFix = HP_FIX;
static const uint32_t hpMotion = HP_MOTION;
static const uint32_t hpPressure = HP_PRESSURE;
static const uint32_t hpRevoke = HP_REVOKE;
static const uint32_t hpGrant = HP_GRANT;
static const uint32_t hpIndependentMode = HP_MODE_INDEPENDENT;
static const uint32_t hpSystemMode = HP_MODE_SYSTEM;
static const uint32_t hpVerifiedSource = HP_SOURCE_VERIFIED;
static const uint32_t hpSystemSource = HP_SOURCE_SYSTEM;
static const uint32_t hpInertialSource = HP_SOURCE_INERTIAL;
static const uint32_t hpBarometerSource = HP_SOURCE_BAROMETER;
static const uint32_t hpExcluded = HP_REASON_SOURCE_EXCLUDED;
static const uint32_t hpDisabled = HP_STATE_DISABLED;
