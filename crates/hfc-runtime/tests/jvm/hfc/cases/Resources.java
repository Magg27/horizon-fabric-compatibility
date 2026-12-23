package hfc.cases;

import java.io.IOException;
import java.io.InputStream;

public final class Resources {
    private static String magic(InputStream in) throws IOException {
        if (in == null) return "missing";
        try (in) {
            return in.read() + "," + in.read() + "," + in.read() + "," + in.read();
        }
    }

    public static String run() throws IOException {
        return "relative=" + magic(Resources.class.getResourceAsStream("Resources.class")) + "\n"
            + "absolute=" + magic(Resources.class.getResourceAsStream("/hfc/cases/Resources.class")) + "\n"
            + "loader=" + magic(Resources.class.getClassLoader().getResourceAsStream("hfc/cases/Resources.class")) + "\n"
            + "missing=" + magic(Resources.class.getResourceAsStream("absent.resource")) + "\n";
    }
}
