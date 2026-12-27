import CoreLocation
#if canImport(hp_ffi)
import hp_ffi
#endif

// Value conversion only. The host supplies both times in the same monotonic epoch.
enum AppleInput {
    // Pass CMAltitudeData.pressure.doubleValue when a reading is available.
    static func pressure(kPa: Double, measuredMS: UInt64, receivedMS: UInt64) -> hp_v2_event {
        var event = hp_v2_event(kind: hpPressure, measuredMS: measuredMS,
                                receivedMS: receivedMS, source: hpBarometerSource)
        event.pressure_pa = kPa * 1_000
        return event
    }

    // Submit only to a separate comparison engine created with hpSystemMode.
    static func comparison(_ location: CLLocation, measuredMS: UInt64,
                           receivedMS: UInt64) -> hp_v2_event? {
        if #available(iOS 15, macOS 12, watchOS 8, tvOS 15, *),
           location.sourceInformation?.isSimulatedBySoftware == true {
            return nil
        }
        guard CLLocationCoordinate2DIsValid(location.coordinate),
              location.horizontalAccuracy.isFinite, location.horizontalAccuracy >= 0
        else { return nil }

        var event = hp_v2_event(kind: hpFix, measuredMS: measuredMS,
                                receivedMS: receivedMS, source: hpSystemSource)
        event.latitude_deg = location.coordinate.latitude
        event.longitude_deg = location.coordinate.longitude
        event.horizontal_error_m = location.horizontalAccuracy
        if location.verticalAccuracy.isFinite, location.verticalAccuracy > 0,
           location.altitude.isFinite {
            event.has_msl = 1
            event.msl_m = location.altitude
            event.has_vertical_error = 1
            event.vertical_error_m = location.verticalAccuracy
        }
        return event
    }
}
