using System;
using System.Globalization;
using HybridPositioning;

// Synthetic observations only. Throw on failure even in release builds.
internal static class Smoke
{
    private const uint SourceExcluded = 20;
    private const uint Disabled = 5;

    private static void Check(bool ok, string message)
    {
        if (!ok) throw new Exception(message);
    }

    private static bool Near(double? value, double expected)
    {
        return value.HasValue && Math.Abs(value.Value - expected) < 1e-6;
    }

    private static Observation Fix(ulong time, double? altitude, Source source = Source.Verified)
    {
        return new Observation(Kind.Fix, time, time) {
            LatitudeDeg = 37, LongitudeDeg = 127, HorizontalErrorM = 3,
            Source = source, AltitudeM = altitude
        };
    }

    private static Observation Pressure(ulong time, double pascals)
    {
        return new Observation(Kind.Pressure, time, time) {
            Source = Source.Barometer, PressurePa = pascals
        };
    }

    private static void CheckSources()
    {
        Observation system = Fix(0, 0, Source.System);
        using (var independent = new Positioning())
        using (var comparison = new Positioning(Mode.System))
        {
            Decision excluded = independent.Push(system);
            Check(excluded.Reason == SourceExcluded && excluded.HasPosition == 0 && excluded.Altitude == null,
                  "System location entered the independent track.");
            Decision zero = comparison.Push(system);
            Check(zero.HasSource == 1 && zero.Source == Source.System && zero.PositionAltitude == 0 &&
                  zero.HasVerticalMeasuredMs == 1 && zero.VerticalMeasuredMs == 0,
                  "Zero altitude or time lost.");
            Decision absent = independent.Push(Fix(1, null));
            Check(absent.HasPosition == 1 && absent.PositionAltitude == null && absent.Altitude == null,
                  "Missing altitude became a reading.");
        }
    }

    public static void Main()
    {
        CheckSources();
        var track = new Positioning();
        using (track)
        {
            track.Push(Fix(1000, 50));
            Decision baseline = track.Push(Pressure(1000, 100000));
            Check(baseline.Up == 0, "Missing pressure baseline.");
            Decision motion = track.Push(new Observation(Kind.Motion, 2000, 2000) {
                Source = Source.Inertial, EastM = 3, NorthM = 4, ErrorM = 0.5
            });
            Check(motion.Synchronized == 0 && motion.Altitude == 50 && motion.PositionAltitude == null,
                  "An older altitude was attached to the new position.");
            Check(!motion.Xyz.HasValue, "Mismatched times produced a combined point.");
            Decision xyz = track.Push(Pressure(2000, 99964));
            Check(xyz.East == 3 && xyz.North == 4 && Near(xyz.Up, 3.0368645) &&
                  Near(xyz.Altitude, 53.0368645) && xyz.PositionAltitude == xyz.Altitude &&
                  xyz.HasPosition == 1 && xyz.Synchronized == 1, "Unexpected XYZ.");
            Coordinates? point = xyz.Xyz;
            Check(point.HasValue && point.Value.X == xyz.East && point.Value.Y == xyz.North &&
                  point.Value.Z == xyz.Up && point.Value.ReferenceMs == 1000 &&
                  point.Value.HorizontalMs == 2000 && point.Value.VerticalMs == 2000,
                  "Bad combined point or clock.");
            Decision freshOrigin = track.Push(Fix(2100, null));
            Check(freshOrigin.Synchronized == 1 && freshOrigin.Up.HasValue && !freshOrigin.Xyz.HasValue,
                  "Synchronized readings from different origins were joined.");
            Console.WriteLine(string.Format(CultureInfo.InvariantCulture,
                "Synthetic E={0:F1} N={1:F1} U={2:F6} MSL={3:F6} m",
                xyz.East, xyz.North, xyz.Up, xyz.Altitude));

            Decision revoked = track.Push(new Observation(Kind.Revoke, 3000, 3000));
            Check(revoked.State == Disabled && revoked.HasPosition == 0 && revoked.East == null &&
                  revoked.Altitude == null && revoked.Up == null, "Revoke retained state.");
            Decision granted = track.Push(new Observation(Kind.Grant, 4000, 4000));
            Check(granted.HasPosition == 0 && granted.Up == null, "Grant restored state.");
        }
        track.Dispose();
        try
        {
            track.Push(new Observation(Kind.Tick, 5000, 5000));
            throw new Exception("Push after disposal succeeded.");
        }
        catch (ObjectDisposedException) { }
        Console.WriteLine("C# binding checks passed");
    }
}
