using System;
using System.Runtime.InteropServices;

namespace HybridPositioning
{
    // A subset of tags for the examples. See include/hybrid_positioning.h.
    internal enum Kind : uint { Fix = 1, Motion = 2, Pressure = 3, Tick = 4, Revoke = 6, Grant = 7 }
    internal enum Source : uint { Verified = 0, System = 4, Inertial = 5, Barometer = 6 }
    internal enum Mode : uint { Independent = 0, System = 2 }

    // Keep all native fields blittable, including presence flags.
    [StructLayout(LayoutKind.Sequential)]
    internal struct Observation
    {
        public Kind Kind;
        public uint HasMsl;
        public ulong MeasuredMs, ReceivedMs;
        public double LatitudeDeg, LongitudeDeg, HorizontalErrorM, MslM;
        public double EastM, NorthM, ErrorM, PressurePa;
        public Source Source;
        public uint HasVerticalError, HasPressureError, AreaId;
        public double VerticalErrorM, PressureErrorPa, UpM;

        public Observation(Kind kind, ulong measuredMs, ulong receivedMs) : this()
        {
            Kind = kind;
            MeasuredMs = measuredMs;
            ReceivedMs = receivedMs;
        }

        public double? AltitudeM
        {
            get { return HasMsl == 1 ? (double?)MslM : null; }
            set
            {
                HasMsl = value.HasValue ? 1u : 0u;
                MslM = value.GetValueOrDefault();
                if (!value.HasValue)
                {
                    HasVerticalError = 0;
                    VerticalErrorM = 0;
                }
            }
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct Coordinates
    {
        public uint HasXyz, Reserved;
        public double X, Y, Z;
        public ulong ReferenceMs, HorizontalMs, VerticalMs;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct Decision
    {
        public uint State, Reason, HasPosition, HasMsl, HasRelative, HasRelativeHeight;
        public ulong MeasuredMs, FixMs, RelativeMs, RelativeHeightMs, PressureReferenceMs;
        public double LatitudeDeg, LongitudeDeg, HorizontalErrorM, MslM;
        public double EastM, NorthM, ErrorM, RelativeHeightM;
        public Mode Mode;
        public uint HasSource;
        public Source Source;
        public uint HasLocal, HasAreaId, AreaId, Synchronized;
        public uint VerticalState, VerticalReason, HasVerticalMsl, HasVerticalUp, HasVerticalError;
        public uint HasVerticalMeasuredMs, HasVerticalReferenceMs, HasVerticalSource;
        public Source VerticalSource;
        public ulong LocalMeasuredMs, LocalReferenceMs;
        public double LocalEastM, LocalNorthM, LocalErrorM;
        public ulong VerticalMeasuredMs, VerticalReferenceMs;
        public double VerticalMslM, VerticalUpM, VerticalErrorM;

        public Coordinates? Xyz { get { return Positioning.GetXyz(this); } }
        public double? East { get { return HasLocal == 1 ? (double?)LocalEastM : null; } }
        public double? North { get { return HasLocal == 1 ? (double?)LocalNorthM : null; } }
        public double? Up { get { return HasVerticalUp == 1 ? (double?)VerticalUpM : null; } }
        public double? Altitude { get { return HasVerticalMsl == 1 ? (double?)VerticalMslM : null; } }
        public double? PositionAltitude { get { return HasMsl == 1 ? (double?)MslM : null; } }
    }

    internal sealed class Positioning : IDisposable
    {
        private const uint InternalError = 4;

        [StructLayout(LayoutKind.Sequential)]
        private struct Config
        {
            public ulong MaxAgeMs, MaxGapMs;
            public double MaxErrorM;
            public ulong MaxVerticalAgeMs, MaxVerticalGapMs;
            public double MaxVerticalErrorM;
            public ulong SyncMs;
            public Mode Mode;
            public uint Reserved;
        }

        private sealed class EngineHandle : SafeHandle
        {
            public EngineHandle() : base(IntPtr.Zero, true) { }
            public override bool IsInvalid { get { return handle == IntPtr.Zero; } }
            protected override bool ReleaseHandle() { return hp_v2_destroy(handle) == 0; }
        }

        private const string Library = "hp_ffi";
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern uint hp_abi_version();
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern uint hp_v2_default_config(out Config config);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern uint hp_v2_create(ref Config config, out EngineHandle engine);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern uint hp_v2_push(EngineHandle engine, ref Observation sample, out Decision decision);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern uint hp_v2_destroy(IntPtr engine);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern uint hp_v2_get_xyz(ref Decision decision, out Coordinates point);

        private readonly object gate = new object();
        private readonly EngineHandle engine;

        public Positioning(Mode mode = Mode.Independent)
        {
            // v2 is additive. hp_abi_version still returns the base version.
            if (IntPtr.Size != 8 || Marshal.SizeOf(typeof(Config)) != 64 ||
                Marshal.SizeOf(typeof(Observation)) != 128 || Marshal.SizeOf(typeof(Decision)) != 272 ||
                Marshal.SizeOf(typeof(Coordinates)) != 56 ||
                Marshal.OffsetOf(typeof(Observation), "Source").ToInt32() != 88 ||
                Marshal.OffsetOf(typeof(Decision), "LocalMeasuredMs").ToInt32() != 192 ||
                hp_abi_version() != 1)
                throw new PlatformNotSupportedException("Expected the 64-bit hp_ffi v2 layout.");

            Config config;
            Check(hp_v2_default_config(out config));
            config.Mode = mode;
            Check(hp_v2_create(ref config, out engine));
            if (engine.IsInvalid)
                throw new InvalidOperationException("Missing engine handle.");
        }

        public Decision Push(Observation sample)
        {
            lock (gate)
            {
                if (engine.IsClosed) throw new ObjectDisposedException("Positioning");
                Decision decision;
                uint status = hp_v2_push(engine, ref sample, out decision);
                if (status == InternalError) engine.Dispose();
                Check(status);
                return decision;
            }
        }

        internal static Coordinates? GetXyz(Decision decision)
        {
            Coordinates point;
            Check(hp_v2_get_xyz(ref decision, out point));
            return point.HasXyz == 1 ? (Coordinates?)point : null;
        }

        private static void Check(uint status)
        {
            if (status != 0) throw new InvalidOperationException("hp_ffi call status " + status);
        }

        public void Dispose()
        {
            lock (gate) engine.Dispose();
        }
    }
}
