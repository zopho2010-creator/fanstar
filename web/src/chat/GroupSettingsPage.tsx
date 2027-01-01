import {Navigate, useParams} from 'react-router-dom';

/** Merged into the group info page; keep this route as a redirect for old links. */
export default function GroupSettingsPage() {
  const {id = ''} = useParams();
  return <Navigate to={id ? `/chat/${id}/info` : '/'} replace />;
}
